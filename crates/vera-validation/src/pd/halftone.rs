// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDHalftone.java

use vera_parser::Result;
use vera_parser::cos::CosObject;

use super::function::PdFunction;

#[derive(Debug, Clone)]
pub struct PdHalftone {
    object: CosObject,
}

impl PdHalftone {
    /// `object` is a name, dictionary or stream.
    pub fn new(object: CosObject) -> Self {
        PdHalftone { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn halftone_type(&self) -> Option<i64> {
        self.object.integer_key("HalftoneType")
    }

    pub fn halftone_name(&self) -> Option<String> {
        match self.object.name() {
            Some(name) => Some(name.value()),
            None => self.object.string_key("HalftoneName"),
        }
    }

    pub fn custom_transfer_function(&self) -> Result<Option<PdFunction>> {
        PdFunction::create(self.object.key("TransferFunction").as_ref())
    }
}
