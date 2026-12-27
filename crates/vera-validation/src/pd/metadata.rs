// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDMetadata.java

use vera_parser::Result;
use vera_parser::cos::{CosObject, CosType, FilterFlags, Name};
use vera_parser::stream::ByteStream;

use super::document::array_items;

#[derive(Debug, Clone)]
pub struct PdMetadata {
    object: CosObject,
}

impl PdMetadata {
    pub fn new(object: CosObject) -> Self {
        PdMetadata { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// Array items that are not names are skipped.
    pub fn filters(&self) -> Vec<Name> {
        match self.object.name_key("Filter") {
            Some(name) => vec![name],
            None => array_items(&self.object, "Filter")
                .iter()
                .filter_map(CosObject::name)
                .collect(),
        }
    }

    /// `getCOSStream()`
    pub fn cos_stream(&self) -> Option<CosObject> {
        Some(self.object.direct_base()).filter(|object| object.cos_type() == CosType::Stream)
    }

    /// `getStream()`: decoded.
    pub fn stream(&self) -> Result<Option<Box<dyn ByteStream>>> {
        self.object.data(FilterFlags::Decode)
    }

    pub fn is_metadata_object(object: &CosObject) -> bool {
        let is_name = |key, value| object.name_key(key).is_some_and(|name| name == value);
        object.cos_type() == CosType::Stream
            && is_name("Type", "Metadata")
            && is_name("Subtype", "XML")
    }
}
