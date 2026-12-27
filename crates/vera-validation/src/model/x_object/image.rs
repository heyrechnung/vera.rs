// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDMaskImage.java,
// GFPDSMaskImage.java, GFPDXImage.java

use std::rc::Rc;

use vera_parser::cos::CosType;

use super::jpeg2000::jpeg2000_object;
use super::x_object_property;
use crate::model::color::optional_color_space;
use crate::model::common::{knows_key, object_id, optional_link, unknown_link};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value, cos};
use crate::pd::color::PdColorSpace;
use crate::pd::image::PdXImage;
use crate::pd::resources::PdResourcesHandler;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Image,
    Mask,
    SoftMask,
}

pub(crate) struct XImage {
    role: Role,
    image: PdXImage,
    handler: Rc<PdResourcesHandler>,
    /// The color that an image mask is painted with.
    fill: Option<Rc<PdColorSpace>>,
}

impl XImage {
    pub fn new(
        image: PdXImage,
        handler: Rc<PdResourcesHandler>,
        fill: Option<Rc<PdColorSpace>>,
    ) -> Self {
        XImage {
            role: Role::Image,
            image,
            handler,
            fill,
        }
    }

    pub fn contains_transparency(&self) -> bool {
        let smask = self.image.object().key("SMask");
        smask.is_some_and(|smask| smask.cos_type() == CosType::Stream)
            || self.image.smask_in_data() > 0
    }

    fn mask(&self, role: Role, image: Option<PdXImage>) -> Links {
        optional_link(image.map(|image| {
            Rc::new(XImage {
                role,
                image,
                handler: Rc::clone(&self.handler),
                fill: None,
            }) as Object
        }))
    }

    /// `getImageCS()`
    fn image_color_space(&self, context: &mut ValidationContext) -> Links {
        if self.image.image_mask() {
            return optional_color_space(self.fill.as_deref(), context);
        }
        let caches = &mut context.caches;
        let color_space = if let Some(name) = self.image.color_space_name() {
            self.handler.color_space(name, true, caches)?
        } else if let Some(color_space) = self.image.color_space() {
            let name = color_space.type_name().into();
            let default = if self.handler.is_default_color_space_used(&name) {
                self.handler.color_space(&name, false, caches)?
            } else {
                None
            };
            Some(default.unwrap_or_else(|| color_space.clone()))
        } else {
            None
        };
        optional_color_space(color_space.as_ref(), context)
    }
}

impl ModelObject<ValidationContext> for XImage {
    fn object_type(&self) -> &'static str {
        match self.role {
            Role::Image => "PDXImage",
            Role::Mask => "PDMaskImage",
            Role::SoftMask => "PDSMaskImage",
        }
    }

    fn id(&self) -> Option<String> {
        object_id(self.image.object(), self.object_type())
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "Interpolate" => Ok(Value::Boolean(self.image.is_interpolate())),
            "containsAlternates" => Ok(knows_key(self.image.object(), "Alternates").into()),
            "BitsPerComponent" => Ok(self.image.bits_per_component().into()),
            "isMask" => Ok(Value::Boolean(self.role == Role::Mask)),
            _ => x_object_property(self.image.object(), self.object_type(), name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match (name, self.role) {
            ("Intent" | "imageCS" | "Mask", Role::Mask)
            | ("imageCS" | "Mask" | "SMask" | "Alternates", Role::SoftMask) => Ok(Vec::new()),
            ("Intent", _) => {
                let intent = self.image.intent();
                optional_link(intent.map(|intent| cos::rendering_intent(&intent)))
            }
            ("imageCS", _) => self.image_color_space(context),
            ("Alternates", _) => {
                let alternates = self.image.alternates(&mut context.caches)?;
                let image = |image| {
                    let handler = Rc::clone(&self.handler);
                    Some(Rc::new(XImage::new(image, handler, self.fill.clone())) as Object)
                };
                Ok(alternates.into_iter().map(image).collect())
            }
            ("jpxStream", _) => {
                let color_space = self.image.object().key("ColorSpace").unwrap_or_default();
                let has_color_space =
                    !color_space.is_empty() && color_space.cos_type() != CosType::Null;
                let jpx = self.image.jpx_stream();
                optional_link(jpx.map(|jpx| jpeg2000_object(jpx.clone(), has_color_space)))
            }
            ("SMask", _) => {
                let smask = self.image.smask(&mut context.caches)?;
                self.mask(Role::SoftMask, smask)
            }
            ("Mask", _) => {
                let mask = self.image.mask(&mut context.caches)?;
                self.mask(Role::Mask, mask)
            }
            _ => unknown_link(self.object_type(), name),
        }
    }
}
