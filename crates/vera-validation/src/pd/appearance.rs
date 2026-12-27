// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDAppearanceEntry.java

use vera_parser::cos::{CosObject, CosType, Name};
use vera_parser::java::JavaHashMap;

/// A stream or a dictionary of streams under `N`, `D` or `R`.
#[derive(Debug, Clone)]
pub struct PdAppearanceEntry {
    object: CosObject,
}

impl PdAppearanceEntry {
    pub(super) fn new(object: CosObject) -> Self {
        PdAppearanceEntry { object }
    }

    pub fn is_sub_dictionary(&self) -> bool {
        self.object.cos_type() == CosType::Dictionary
    }

    /// `getSubDictionary().values()` in the order of Java or the only stream
    /// of `getAppearanceStream()`. Streams of a dictionary are resolved, so
    /// they no longer count as indirect.
    pub fn appearance_streams(&self) -> Vec<CosObject> {
        if !self.is_sub_dictionary() {
            return vec![self.object.clone()];
        }
        let object = self.object.direct_base();
        let mut streams: JavaHashMap<Name, CosObject> = JavaHashMap::new();
        for (key, value) in object.as_dictionary().into_iter().flatten() {
            let value = value.direct_base();
            if value.cos_type() == CosType::Stream {
                streams.insert(key.clone(), value);
            }
        }
        streams.values().cloned().collect()
    }
}
