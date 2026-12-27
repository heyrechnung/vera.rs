// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/COSArray.java

use super::CosObject;
use crate::{Error, Result};

#[derive(Debug, Clone, Default)]
pub struct CosArray {
    pub(crate) items: Vec<CosObject>,
}

impl CosArray {
    pub fn new(items: Vec<CosObject>) -> Self {
        CosArray { items }
    }

    pub fn from_reals(values: &[f64]) -> Self {
        CosArray {
            items: values.iter().map(|&value| CosObject::from(value)).collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Items as written in the file, references are not resolved.
    pub fn items(&self) -> &[CosObject] {
        &self.items
    }

    /// `at(int)`: empty past the end.
    pub fn at(&self, index: usize) -> CosObject {
        self.items.get(index).cloned().unwrap_or_default()
    }

    pub fn add(&mut self, value: CosObject) {
        self.items.push(value);
    }

    /// `insert(int, COSObject)`
    pub fn insert(&mut self, index: usize, value: CosObject) -> Result<()> {
        if index > self.items.len() {
            return Err(Error::runtime(format!(
                "Index: {index}, Size: {}",
                self.items.len()
            )));
        }
        self.items.insert(index, value);
        Ok(())
    }
}
