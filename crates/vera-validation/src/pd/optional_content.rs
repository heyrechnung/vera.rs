// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/optionalcontent/PDOptionalContentProperties.java

use vera_parser::cos::{CosObject, CosType};

use super::document::array_items;

#[derive(Debug, Clone)]
pub struct PdOptionalContentProperties {
    object: CosObject,
}

impl PdOptionalContentProperties {
    pub fn new(object: CosObject) -> Self {
        PdOptionalContentProperties { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// Names of the dictionaries in `OCGs`, empty where `Name` is no string.
    pub fn group_names(&self) -> Vec<String> {
        array_items(&self.object, "OCGs")
            .iter()
            .filter(|item| item.cos_type() == CosType::Dictionary)
            .map(|item| item.string_key("Name").unwrap_or_default())
            .collect()
    }
}
