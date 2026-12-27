// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDSignature.java

use vera_parser::cos::{CosObject, CosType};
use vera_parser::{Error, Result};

use super::document::{array_items, typed_key};

#[derive(Debug, Clone)]
pub struct PdSignature {
    object: CosObject,
}

impl PdSignature {
    /// `object` is the signature dictionary itself, not a reference to it.
    pub fn new(object: CosObject) -> Self {
        PdSignature { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// `None` without an array of at least four items. An error if one of
    /// the first four is neither a number nor a string.
    pub fn byte_range(&self) -> Result<Option<[i32; 4]>> {
        let items = array_items(&self.object, "ByteRange");
        let [a, b, c, d, ..] = items.as_slice() else {
            return Ok(None);
        };
        let int = |item: &CosObject| {
            let value = item
                .integer()
                .ok_or_else(|| Error::runtime("ByteRange contains an item that is no number"))?;
            Ok::<_, Error>(value as i32)
        };
        Ok(Some([int(a)?, int(b)?, int(c)?, int(d)?]))
    }

    /// The items of `getReference()`.
    pub fn reference(&self) -> Vec<CosObject> {
        array_items(&self.object, "Reference")
    }

    pub fn contents(&self) -> Option<CosObject> {
        typed_key(&self.object, "Contents", CosType::String).map(|value| value.direct_base())
    }
}
