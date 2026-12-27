// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/images/PDXObject.java,
// PDXImage.java, PDXForm.java, PDXPostScript.java

mod inline_image;

pub use inline_image::{PdInlineImage, inline_image_key};

use std::sync::Arc;

use vera_parser::cos::{CosFilters, CosKey, CosObject, CosType, FilterFlags, Name};
use vera_parser::{Error, Result};

use super::color::{PdColorSpace, color_space, from_jpx};
use super::group::PdGroup;
use super::pattern::own_resources;
use super::resources::{PdCaches, PdResources};
use crate::external::Jpeg2000;

/// `PDXObject`
#[derive(Debug, Clone)]
pub enum PdXObject {
    Image(PdXImage),
    Form(PdXForm),
    PostScript(CosObject),
}

impl PdXObject {
    pub fn key(&self) -> Option<CosKey> {
        let object = match self {
            PdXObject::Image(image) => image.object(),
            PdXObject::Form(form) => form.object(),
            PdXObject::PostScript(object) => object,
        };
        object.object_key()
    }

    /// `getTypedPDXObject`: `None` for an unknown `Subtype`.
    pub fn create(
        object: Option<&CosObject>,
        resources: Option<&PdResources>,
        caches: &mut PdCaches,
    ) -> Result<Option<Self>> {
        let Some(object) = object else {
            return Ok(None);
        };
        let Some(subtype) = object.name_key("Subtype") else {
            return Ok(None);
        };
        Ok(match subtype.as_bytes() {
            b"Image" => Some(PdXObject::Image(PdXImage::new(object, resources, caches)?)),
            b"Form" => Some(PdXObject::Form(PdXForm::new(object.clone()))),
            b"PS" => Some(PdXObject::PostScript(object.clone())),
            _ => None,
        })
    }

    pub fn object(&self) -> &CosObject {
        match self {
            PdXObject::Image(image) => image.object(),
            PdXObject::Form(form) => form.object(),
            PdXObject::PostScript(object) => object,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PdXImage {
    object: CosObject,
    resources: Option<PdResources>,
    color_space_name: Option<Name>,
    color_space: Option<PdColorSpace>,
    jpx_stream: Option<Arc<Jpeg2000>>,
}

impl PdXImage {
    pub fn new(
        object: &CosObject,
        resources: Option<&PdResources>,
        caches: &mut PdCaches,
    ) -> Result<Self> {
        let mut image = PdXImage {
            object: object.clone(),
            resources: resources.cloned(),
            color_space_name: None,
            color_space: None,
            jpx_stream: None,
        };
        let filters = filter_names(object.key("Filter").as_ref());
        if filters.iter().any(|filter| *filter == "JPXDecode") {
            let jpx = read_jpx(object)?;
            if let Some(color_space) = &jpx.image_color_space {
                image.color_space = Some(from_jpx(color_space, caches)?);
            }
            image.jpx_stream = Some(Arc::new(jpx));
        }
        let raw_color_space = object.key("ColorSpace").unwrap_or_default();
        let direct = raw_color_space.direct_base();
        if let Some(name) = direct.as_name() {
            image.color_space_name = Some(name.clone());
        } else if let Some(array) = direct.as_array() {
            match array.items() {
                [item] if item.cos_type() == CosType::Name => image.color_space_name = item.name(),
                _ => {
                    image.color_space =
                        color_space(Some(&raw_color_space), resources, false, caches)?
                }
            }
        }
        Ok(image)
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// `getImageCS()`: from the JPEG 2000 data or an array in `ColorSpace`. A
    /// name is not resolved, see [`PdXImage::color_space_name`].
    pub fn color_space(&self) -> Option<&PdColorSpace> {
        self.color_space.as_ref()
    }

    /// `getImageCSName()`
    pub fn color_space_name(&self) -> Option<&Name> {
        self.color_space_name.as_ref()
    }

    pub fn jpx_stream(&self) -> Option<&Jpeg2000> {
        self.jpx_stream.as_deref()
    }

    pub fn is_interpolate(&self) -> bool {
        self.object.boolean_key("Interpolate").unwrap_or(false)
    }

    /// Fails where veraPDF gets null for the list and dereferences it: an
    /// alternate image is not a stream.
    pub fn alternates(&self, caches: &mut PdCaches) -> Result<Vec<PdXImage>> {
        let alternates = self
            .object
            .key("Alternates")
            .unwrap_or_default()
            .direct_base();
        let items = alternates.as_array().map_or(&[][..], |array| array.items());
        let mut images = Vec::new();
        for item in items {
            if item.cos_type() != CosType::Dictionary {
                continue;
            }
            let Some(image) = stream_key(item, "Image") else {
                return Err(Error::runtime(
                    "NullPointerException: alternate image is not a stream",
                ));
            };
            images.push(PdXImage::new(&image, self.resources.as_ref(), caches)?);
        }
        Ok(images)
    }

    pub fn intent(&self) -> Option<Name> {
        self.object.name_key("Intent")
    }

    pub fn bits_per_component(&self) -> Option<i64> {
        self.object.integer_key("BitsPerComponent")
    }

    pub fn image_mask(&self) -> bool {
        self.object.boolean_key("ImageMask").unwrap_or(false)
    }

    pub fn mask(&self, caches: &mut PdCaches) -> Result<Option<PdXImage>> {
        stream_key(&self.object, "Mask")
            .map(|mask| PdXImage::new(&mask, self.resources.as_ref(), caches))
            .transpose()
    }

    /// Unlike the mask, the soft mask does not see the resources of the image.
    pub fn smask(&self, caches: &mut PdCaches) -> Result<Option<PdXImage>> {
        stream_key(&self.object, "SMask")
            .map(|smask| PdXImage::new(&smask, None, caches))
            .transpose()
    }

    pub fn smask_in_data(&self) -> i32 {
        self.object.integer_key("SMaskInData").unwrap_or(0) as i32
    }
}

fn stream_key(object: &CosObject, key: &str) -> Option<CosObject> {
    object
        .key(key)
        .filter(|value| value.cos_type() == CosType::Stream)
}

/// Reads the raw data. With another filter in front of `JPXDecode` they are
/// not recognized and give the default values.
fn read_jpx(object: &CosObject) -> Result<Jpeg2000> {
    match object.data(FilterFlags::RawData)? {
        Some(mut data) => Jpeg2000::from_stream(&mut *data),
        None => Err(Error::runtime(
            "NullPointerException: JPXDecode image is not a stream",
        )),
    }
}

/// `getFilters()`: empty if any item is not a name.
fn filter_names(filter: Option<&CosObject>) -> Vec<Name> {
    let filters = filter.map(CosFilters::new).unwrap_or_default();
    let names: Option<Vec<Name>> = filters.names().iter().cloned().collect();
    names.unwrap_or_default()
}

#[derive(Debug, Clone)]
pub struct PdXForm {
    object: CosObject,
}

impl PdXForm {
    pub fn new(object: CosObject) -> Self {
        PdXForm { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// `getContents()`: the form is its own content stream.
    pub fn contents(&self) -> &CosObject {
        &self.object
    }

    pub fn subtype2(&self) -> Option<Name> {
        self.object.name_key("Subtype2")
    }

    pub fn group(&self) -> Option<PdGroup> {
        let group = self.object.key("Group")?;
        (group.cos_type() == CosType::Dictionary).then(|| PdGroup::new(group))
    }

    pub fn resources(&self, caches: &mut PdCaches) -> PdResources {
        own_resources(&self.object, caches)
    }
}
