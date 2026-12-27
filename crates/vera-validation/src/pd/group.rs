// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDGroup.java

use vera_parser::Result;
use vera_parser::cos::{CosObject, Name};

use super::color::{PdColorSpace, color_space};
use super::resources::{PdCaches, PdResources};

#[derive(Debug, Clone)]
pub struct PdGroup {
    object: CosObject,
}

impl PdGroup {
    pub fn new(object: CosObject) -> Self {
        PdGroup { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn subtype(&self) -> Option<Name> {
        self.object.name_key("S")
    }

    /// `getColorSpace()` and `getColorSpace(PDResources)`
    pub fn color_space(
        &self,
        resources: Option<&PdResources>,
        caches: &mut PdCaches,
    ) -> Result<Option<PdColorSpace>> {
        color_space(self.object.key("CS").as_ref(), resources, false, caches)
    }

    pub fn is_isolated(&self) -> bool {
        self.object.boolean_key("I").unwrap_or(false)
    }
}
