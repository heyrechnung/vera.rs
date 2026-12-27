// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/images/PDInlineImage.java

use vera_parser::Result;
use vera_parser::cos::{CosObject, Name};

use super::filter_names;
use crate::pd::color::{PdColorSpace, color_space, default_color_space_name};
use crate::pd::resources::{PdCaches, PdResources};

/// `getInlineImageKey`: the abbreviated key wins over the full one.
pub fn inline_image_key(image: &CosObject, key: &str) -> CosObject {
    let abbreviation = match key {
        "BitsPerComponent" => "BPC",
        "ColorSpace" => "CS",
        "Decode" => "D",
        "DecodeParms" => "DP",
        "Filter" => "F",
        "Height" => "H",
        "ImageMask" => "IM",
        "Interpolate" => "I",
        "Length" => "L",
        "Width" => "W",
        _ => key,
    };
    let key = match image.known_key(abbreviation) {
        Some(true) => abbreviation,
        _ => key,
    };
    image.key(key).unwrap_or_default()
}

/// `replaceAbbreviation`
fn expand_abbreviation(name: Name) -> Name {
    match name.as_bytes() {
        b"G" => "DeviceGray",
        b"RGB" => "DeviceRGB",
        b"CMYK" => "DeviceCMYK",
        b"I" => "Indexed",
        b"AHx" => "ASCIIHexDecode",
        b"A85" => "ASCII85Decode",
        b"LZW" => "LZWDecode",
        b"Fl" => "FlateDecode",
        b"RL" => "RunLengthDecode",
        b"CCF" => "CCITTFaxDecode",
        b"DCT" => "DCTDecode",
        _ => return name,
    }
    .into()
}

#[derive(Debug, Clone)]
pub struct PdInlineImage {
    object: CosObject,
    image_resources: Option<PdResources>,
    page_resources: Option<PdResources>,
}

impl PdInlineImage {
    pub fn new(
        object: CosObject,
        image_resources: Option<PdResources>,
        page_resources: Option<PdResources>,
    ) -> Self {
        PdInlineImage {
            object,
            image_resources,
            page_resources,
        }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn is_interpolate(&self) -> bool {
        inline_image_key(&self.object, "Interpolate")
            .boolean()
            .unwrap_or(false)
    }

    pub fn bits_per_component(&self) -> Option<i64> {
        inline_image_key(&self.object, "BitsPerComponent").integer()
    }

    /// `getCOSFilters()`: as written, abbreviated or not.
    pub fn cos_filters(&self) -> Vec<Name> {
        filter_names(Some(&inline_image_key(&self.object, "Filter")))
    }

    /// `getImageCS()`. Java expands the abbreviation in the dictionary itself,
    /// here it stays as written. Names inside an array are never expanded.
    pub fn color_space(&self, caches: &mut PdCaches) -> Result<Option<PdColorSpace>> {
        let mut base = inline_image_key(&self.object, "ColorSpace");
        if let Some(name) = base.name() {
            let name = expand_abbreviation(name);
            if let Some(color_space) = self.default_color_space(&name, caches)? {
                return Ok(Some(color_space));
            }
            base = name.into();
        }
        if let Some(resources) = &self.image_resources
            && let Some(result) = color_space(Some(&base), Some(resources), false, caches)?
        {
            return Ok(Some(result));
        }
        color_space(Some(&base), self.page_resources.as_ref(), false, caches)
    }

    /// Resolves with `was_default` false, unlike
    /// [`PdResources::default_color_space`]. Both share one cache.
    fn default_color_space(
        &self,
        name: &Name,
        caches: &mut PdCaches,
    ) -> Result<Option<PdColorSpace>> {
        let resources = self
            .image_resources
            .as_ref()
            .or(self.page_resources.as_ref());
        match (resources, default_color_space_name(resources, name)) {
            (Some(resources), Some(default_name)) => {
                resources.color_space(&default_name.into(), false, caches)
            }
            _ => Ok(None),
        }
    }

    pub fn image_mask(&self) -> bool {
        inline_image_key(&self.object, "ImageMask")
            .boolean()
            .unwrap_or(false)
    }

    pub fn intent(&self) -> Option<Name> {
        self.object.name_key("Intent")
    }
}
