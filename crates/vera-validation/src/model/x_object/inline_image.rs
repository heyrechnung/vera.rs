// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDInlineImage.java

use std::rc::Rc;

use vera_parser::cos::CosObject;
use vera_parser::{Error, Result};

use crate::model::color::{color_space_object, optional_color_space};
use crate::model::common::{knows_key, object_id, optional_link, unknown_link, unknown_property};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value, cos};
use crate::pd::color::PdColorSpace;
use crate::pd::image::PdInlineImage;
use crate::pd::resources::PdResourcesHandler;

const TYPE: &str = "PDInlineImage";

struct InlineImage {
    image: PdInlineImage,
    /// The color that an image mask is painted with.
    fill: Option<Rc<PdColorSpace>>,
}

pub(crate) fn inline_image_object(
    parameters: CosObject,
    handler: &PdResourcesHandler,
    fill: Option<Rc<PdColorSpace>>,
) -> Object {
    let image = PdInlineImage::new(
        parameters,
        handler.object_resources().cloned(),
        handler.page_resources().cloned(),
    );
    Rc::new(InlineImage { image, fill })
}

impl InlineImage {
    /// The operand before `BI` can take the place of the parameters.
    fn check_parameters(&self) -> Result<()> {
        match self.image.object().known_key("I") {
            Some(_) => Ok(()),
            None => Err(Error::runtime(
                "NullPointerException: parameters of an inline image are not a dictionary",
            )),
        }
    }
}

impl ModelObject<ValidationContext> for InlineImage {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn id(&self) -> Option<String> {
        object_id(self.image.object(), TYPE)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        let object = self.image.object();
        if matches!(name, "Interpolate" | "BitsPerComponent") {
            self.check_parameters()?;
        }
        match name {
            "Interpolate" => Ok(Value::Boolean(self.image.is_interpolate())),
            "BitsPerComponent" => Ok(self.image.bits_per_component().into()),
            "isMask" => Ok(Value::Boolean(false)),
            "Subtype" => Ok(Value::Null),
            "containsOPI" => Ok(knows_key(object, "OPI").into()),
            "containsSMask" => Ok(knows_key(object, "SMask").into()),
            "containsAlternates" => Ok(knows_key(object, "Alternates").into()),
            _ => unknown_property(TYPE, name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        if matches!(name, "F" | "imageCS") {
            self.check_parameters()?;
        }
        match name {
            "F" => Ok(self
                .image
                .cos_filters()
                .iter()
                .map(|filter| Some(cos::inline_image_filter(filter)))
                .collect()),
            "Intent" => {
                let intent = self.image.intent();
                optional_link(intent.map(|intent| cos::rendering_intent(&intent)))
            }
            "imageCS" if self.image.image_mask() => {
                optional_color_space(self.fill.as_deref(), context)
            }
            "imageCS" => {
                let color_space = self.image.color_space(&mut context.caches)?;
                optional_link(color_space_object(color_space.as_ref(), context)?)
            }
            "Alternates" | "jpxStream" | "SMask" | "Mask" => Ok(Vec::new()),
            _ => unknown_link(TYPE, name),
        }
    }
}
