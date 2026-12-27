// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/COSTrailer.java

use super::{CosDictionary, CosObject};
use crate::{Error, Result};

#[derive(Debug, Clone)]
pub struct CosTrailer {
    object: CosObject,
}

impl Default for CosTrailer {
    fn default() -> Self {
        CosTrailer::new(CosDictionary::new().into())
    }
}

impl CosTrailer {
    pub fn new(object: CosObject) -> Self {
        CosTrailer { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn size(&self) -> Result<Option<i64>> {
        self.direct_integer("Size")
    }

    pub fn prev(&self) -> Result<Option<i64>> {
        self.direct_integer("Prev")
    }

    fn direct_integer(&self, key: &str) -> Result<Option<i64>> {
        match self.object.key(key) {
            Some(value) if value.is_indirect() => Err(Error::runtime(format!(
                "Entry {key} in trailer is indirect"
            ))),
            Some(value) => Ok(value.integer()),
            None => Ok(None),
        }
    }

    pub fn xref_stm(&self) -> Option<i64> {
        self.object.integer_key("XRefStm")
    }

    pub fn root(&self) -> Option<CosObject> {
        self.object.key("Root")
    }

    pub fn encrypt(&self) -> Option<CosObject> {
        self.object.key("Encrypt")
    }

    pub fn info(&self) -> Option<CosObject> {
        self.object.key("Info")
    }

    pub fn id(&self) -> Option<CosObject> {
        self.object.key("ID")
    }
}
