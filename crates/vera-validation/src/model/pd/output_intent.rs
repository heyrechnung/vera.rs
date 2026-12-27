// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/pd/{GFOutputIntents, GFPDOutputIntent}.java

use std::rc::Rc;

use super::super::color::icc_output_profile;
use super::super::common::{knows_key, link, object_id, unknown_link, unknown_property};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use super::object_property;
use crate::pd::output_intent::PdOutputIntent;

const OUTPUT_INTENTS: &str = "OutputIntents";
const OUTPUT_INTENT: &str = "PDOutputIntent";

pub(super) fn output_intents_link(intents: Vec<PdOutputIntent>) -> Links {
    if intents.is_empty() {
        return Ok(Vec::new());
    }
    link(Rc::new(OutputIntents(intents)))
}

/// `GFOutputIntents.getColorSpace()`
pub(super) fn output_color_space(
    intents: &[PdOutputIntent],
    context: &mut ValidationContext,
) -> ModelResult<Value> {
    for intent in intents {
        if let Some(color_space) = intent.color_space(&mut context.caches)? {
            return Ok(color_space.into());
        }
    }
    Ok(Value::Null)
}

struct OutputIntents(Vec<PdOutputIntent>);

impl OutputIntents {
    /// Each profile once.
    fn profile_keys(&self) -> Vec<String> {
        let mut keys = Vec::new();
        for intent in &self.0 {
            if let Some(key) = intent.dest_output_profile_indirect()
                && !keys.contains(&key)
            {
                keys.push(key);
            }
        }
        keys
    }
}

impl ModelObject<ValidationContext> for OutputIntents {
    fn object_type(&self) -> &'static str {
        OUTPUT_INTENTS
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "sameOutputProfileIndirect" => Ok((self.profile_keys().len() <= 1).into()),
            "outputProfileIndirects" => Ok(self.profile_keys().join(",").into()),
            _ => unknown_property(OUTPUT_INTENTS, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "outputIntents" => Ok(self
                .0
                .iter()
                .map(|intent| Some(Rc::new(OutputIntent(intent.clone())) as Object))
                .collect()),
            _ => unknown_link(OUTPUT_INTENTS, name),
        }
    }
}

struct OutputIntent(PdOutputIntent);

impl ModelObject<ValidationContext> for OutputIntent {
    fn object_type(&self) -> &'static str {
        OUTPUT_INTENT
    }

    fn id(&self) -> Option<String> {
        object_id(self.0.object(), OUTPUT_INTENT)
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "destOutputProfileIndirect" => Ok(self.0.dest_output_profile_indirect().into()),
            "containsDestOutputProfileRef" => {
                Ok(knows_key(self.0.object(), "DestOutputProfileRef").into())
            }
            "S" => Ok(self.0.subtype().into()),
            "ICCProfileMD5" => match self.0.dest_output_profile() {
                Some(profile) => Ok(context.caches.icc_profile(&profile)?.md5()?.into()),
                None => Ok(Value::Null),
            },
            _ => object_property(OUTPUT_INTENT, self.0.object(), name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "destProfile" => match self.0.dest_output_profile() {
                Some(profile) => {
                    let profile = context.caches.icc_profile(&profile)?;
                    link(icc_output_profile(profile, self.0.subtype(), context)?)
                }
                None => Ok(Vec::new()),
            },
            _ => unknown_link(OUTPUT_INTENT, name),
        }
    }
}
