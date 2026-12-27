// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CharacterCollections.java

use super::data::cid_system_info::CHARACTER_COLLECTIONS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CidSystemInfo {
    pub registry: &'static str,
    pub ordering: &'static str,
    pub supplement: i32,
}

/// Character collection of a predefined CMap for PDF 1.4, PDF 1.7 and PDF 2.0, in this order.
pub fn character_collections(cmap_name: &str) -> Option<&'static [Option<CidSystemInfo>; 3]> {
    let index = CHARACTER_COLLECTIONS
        .binary_search_by_key(&cmap_name, |entry| entry.0)
        .ok()?;
    CHARACTER_COLLECTIONS.get(index).map(|entry| &entry.1)
}
