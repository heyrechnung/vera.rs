// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFICCInputProfile.java,
// GFICCOutputProfile.java, GFICCProfile.java

use std::rc::Rc;

use vera_parser::Result;

use crate::model::common::{unknown_link, unknown_property};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use crate::pd::color::IccProfileStream;

struct IccProfileObject {
    object_type: &'static str,
    profile: IccProfileStream,
    /// `S` of the output intent.
    subtype: Option<String>,
}

pub(crate) fn icc_input_profile(
    profile: IccProfileStream,
    context: &mut ValidationContext,
) -> Result<Object> {
    create("ICCInputProfile", profile, None, context)
}

pub(crate) fn icc_output_profile(
    profile: IccProfileStream,
    subtype: Option<String>,
    context: &mut ValidationContext,
) -> Result<Object> {
    create("ICCOutputProfile", profile, subtype, context)
}

fn create(
    object_type: &'static str,
    profile: IccProfileStream,
    subtype: Option<String>,
    context: &mut ValidationContext,
) -> Result<Object> {
    // Java compares the number of components, which can fail
    profile.alternate(&mut context.caches)?;
    Ok(Rc::new(IccProfileObject {
        object_type,
        profile,
        subtype,
    }))
}

impl ModelObject<ValidationContext> for IccProfileObject {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        let profile = self.profile.profile();
        match name {
            "N" => Ok(self.profile.number_of_colorants().into()),
            "deviceClass" => Ok(profile.device_class().into()),
            "colorSpace" => Ok(profile.color_space().into()),
            "version" => Ok(profile.version().map_or(Value::Null, Value::Real)),
            "S" => Ok(self.subtype.clone().into()),
            _ => unknown_property(self.object_type, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(self.object_type, name)
    }
}
