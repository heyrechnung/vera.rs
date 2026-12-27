// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model
// GFTransparencyColorSpace.java

use std::rc::Rc;

use crate::model::common::{unknown_link, unknown_property};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use crate::pd::color::{PdColorSpace, PdColorSpaceKind};

const TYPE: &str = "TransparencyColorSpace";

struct TransparencyColorSpace(Option<PdColorSpace>);

pub(crate) fn transparency_color_space_object(color_space: Option<PdColorSpace>) -> Object {
    Rc::new(TransparencyColorSpace(color_space))
}

impl ModelObject<ValidationContext> for TransparencyColorSpace {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            // the rules after this one compare with the color space set here
            "colorSpaceType" => {
                context
                    .content
                    .set_current_transparency_color_space(self.0.clone());
                Ok(match &self.0 {
                    Some(color_space) => match color_space.kind() {
                        PdColorSpaceKind::IccBased(icc_based) => icc_based.color_space_type(),
                        _ => Some(color_space.type_name().to_owned()),
                    },
                    None => None,
                }
                .into())
            }
            _ => unknown_property(TYPE, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(TYPE, name)
    }
}
