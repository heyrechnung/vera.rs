// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDOutputIntent.java

use vera_parser::Result;
use vera_parser::cos::{CosObject, CosType};

use super::document::{array_items, typed_key};
use super::resources::PdCaches;

#[derive(Debug, Clone)]
pub struct PdOutputIntent {
    object: CosObject,
}

/// `getOutputIntents()` of the catalog and of a page.
pub(super) fn output_intents(object: &CosObject) -> Vec<PdOutputIntent> {
    array_items(object, "OutputIntents")
        .into_iter()
        .filter(|item| item.cos_type().is_dictionary_based())
        .map(|object| PdOutputIntent { object })
        .collect()
}

impl PdOutputIntent {
    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// The entry `S`.
    pub fn subtype(&self) -> Option<String> {
        self.object.name_key_string_value("S")
    }

    /// The stream behind `getDestOutputProfile()`.
    pub fn dest_output_profile(&self) -> Option<CosObject> {
        typed_key(&self.object, "DestOutputProfile", CosType::Stream)
    }

    /// Number and generation, also if the object is missing or no stream.
    pub fn dest_output_profile_indirect(&self) -> Option<String> {
        let key = self.object.key("DestOutputProfile")?.reference_key()?;
        Some(format!("{} {}", key.number, key.generation))
    }
    /// `getColorSpace()`: the signature in the profile header. An unreadable
    /// profile is an error for every subtype.
    pub fn color_space(&self, caches: &mut PdCaches) -> Result<Option<String>> {
        let Some(stream) = self.dest_output_profile() else {
            return Ok(None);
        };
        let profile = caches.icc_profile(&stream)?;
        if self.subtype().as_deref() != Some("GTS_PDFA1") {
            return Ok(None);
        }
        Ok(profile.profile().color_space())
    }
}
