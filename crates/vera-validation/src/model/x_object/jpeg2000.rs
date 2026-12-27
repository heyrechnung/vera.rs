// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFJPEG2000.java

use std::rc::Rc;

use crate::external::Jpeg2000;
use crate::model::common::{unknown_link, unknown_property};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};

const TYPE: &str = "JPEG2000";

struct Jpeg2000Object {
    jpeg2000: Jpeg2000,
    has_color_space: bool,
}

/// `has_color_space`: the image dictionary has the key `ColorSpace`.
pub(super) fn jpeg2000_object(jpeg2000: Jpeg2000, has_color_space: bool) -> Object {
    Rc::new(Jpeg2000Object {
        jpeg2000,
        has_color_space,
    })
}

impl ModelObject<ValidationContext> for Jpeg2000Object {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        let jpeg2000 = &self.jpeg2000;
        match name {
            "nrColorChannels" => Ok(Some(jpeg2000.number_of_color_channels).into()),
            "nrColorSpaceSpecs" => Ok(Some(jpeg2000.number_of_color_space_specs).into()),
            "nrColorSpacesWithApproxField" => {
                Ok(Some(jpeg2000.number_of_color_spaces_with_approx_field).into())
            }
            "colrMethod" => Ok(Some(jpeg2000.colr_method).into()),
            "colrEnumCS" => Ok(jpeg2000.colr_enum_cs.into()),
            "bitDepth" => Ok(Some(jpeg2000.bit_depth).into()),
            "bpccBoxPresent" => Ok(Value::Boolean(jpeg2000.bpcc_box_present)),
            "hasColorSpace" => Ok(Value::Boolean(self.has_color_space)),
            _ => unknown_property(TYPE, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(TYPE, name)
    }
}
