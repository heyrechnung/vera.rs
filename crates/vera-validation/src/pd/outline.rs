// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDOutlineDictionary.java,
// pd/PDOutlineItem.java

use vera_parser::cos::CosObject;

use super::action::PdAction;
use super::document::dictionary_based_key;

#[derive(Debug, Clone)]
pub struct PdOutlineDictionary {
    object: CosObject,
}

impl PdOutlineDictionary {
    pub fn new(object: CosObject) -> Self {
        PdOutlineDictionary { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn first(&self) -> Option<PdOutlineItem> {
        outline_item(&self.object, "First")
    }
}

#[derive(Debug, Clone)]
pub struct PdOutlineItem {
    object: CosObject,
}

impl PdOutlineItem {
    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn first(&self) -> Option<PdOutlineItem> {
        outline_item(&self.object, "First")
    }

    pub fn next(&self) -> Option<PdOutlineItem> {
        outline_item(&self.object, "Next")
    }

    /// `getAction()`: also a stream, unlike the action of an annotation.
    pub fn action(&self) -> Option<PdAction> {
        dictionary_based_key(&self.object, "A").map(PdAction::new)
    }
}

fn outline_item(object: &CosObject, key: &str) -> Option<PdOutlineItem> {
    dictionary_based_key(object, key).map(|object| PdOutlineItem { object })
}
