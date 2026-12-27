// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDAnnotation.java,
// pd/PD3DStream.java, pd/annotations/PDWidgetAnnotation.java

use std::collections::HashSet;

use vera_parser::cos::{CosObject, CosType, Name, real_array};
use vera_parser::{Error, Result};

use super::action::{ActionTrigger, PdAction, PdAdditionalActions};
use super::appearance::PdAppearanceEntry;
use super::document::{dictionary_based_key, typed_key};

#[derive(Debug, Clone)]
pub struct PdAnnotation {
    object: CosObject,
}

impl PdAnnotation {
    pub fn new(object: CosObject) -> Self {
        PdAnnotation { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn subtype(&self) -> Option<Name> {
        self.object.name_key("Subtype")
    }

    /// The flags.
    pub fn f(&self) -> Option<i64> {
        self.object.integer_key("F")
    }

    pub fn struct_parent(&self) -> Option<i64> {
        self.object.integer_key("StructParent")
    }

    /// Empty if the entry is missing.
    pub fn bm(&self) -> CosObject {
        self.object.key("BM").unwrap_or_default()
    }

    pub fn ca(&self) -> Option<f64> {
        self.object.real_key("CA")
    }

    /// `getFT()`: the first `FT` on the way up, `None` if it is no name.
    pub fn ft(&self) -> Result<Option<Name>> {
        let mut visited = HashSet::new();
        let mut current = self.object.clone();
        loop {
            if current.object_key().is_some_and(|key| !visited.insert(key)) {
                return Err(Error::runtime("Loop in field tree"));
            }
            let object = current.direct_base();
            if object.known_key("FT") == Some(true) {
                return Ok(object.name_key("FT"));
            }
            match dictionary_based_key(&object, "Parent") {
                Some(parent) => current = parent,
                None => return Ok(None),
            }
        }
    }

    /// Any number of items.
    pub fn rect(&self) -> Option<Vec<f64>> {
        real_array(&self.object.key("Rect")?)
    }

    /// `getCOSC()`: an array.
    pub fn cos_c(&self) -> Option<CosObject> {
        typed_key(&self.object, "C", CosType::Array)
    }

    /// `getCOSIC()`: an array.
    pub fn cos_ic(&self) -> Option<CosObject> {
        typed_key(&self.object, "IC", CosType::Array)
    }

    /// `getCOSAP()`: a dictionary.
    pub fn cos_ap(&self) -> Option<CosObject> {
        typed_key(&self.object, "AP", CosType::Dictionary)
    }

    pub fn normal_appearance(&self) -> Option<PdAppearanceEntry> {
        self.appearance_entry("N")
    }

    pub fn rollover_appearance(&self) -> Option<PdAppearanceEntry> {
        self.appearance_entry("R")
    }

    pub fn down_appearance(&self) -> Option<PdAppearanceEntry> {
        self.appearance_entry("D")
    }

    fn appearance_entry(&self, key: &str) -> Option<PdAppearanceEntry> {
        dictionary_based_key(&self.cos_ap()?, key).map(PdAppearanceEntry::new)
    }

    pub fn a(&self) -> Option<PdAction> {
        typed_key(&self.object, "A", CosType::Dictionary).map(PdAction::new)
    }

    pub fn additional_actions(&self) -> Option<PdAdditionalActions> {
        let is_widget = self.subtype().is_some_and(|subtype| subtype == "Widget");
        let trigger = if is_widget {
            ActionTrigger::WidgetAnnotation
        } else {
            ActionTrigger::Annotation
        };
        typed_key(&self.object, "AA", CosType::Dictionary)
            .map(|object| PdAdditionalActions::new(object, trigger))
    }

    /// `get3DD()`: directly or behind a 3D reference dictionary.
    pub fn stream_3d(&self) -> Option<Pd3dStream> {
        let has_type = |object: &CosObject, value: &str| {
            object.name_key("Type").is_some_and(|name| name == value)
        };
        let mut object = self.object.key("3DD")?;
        if object.cos_type() == CosType::Dictionary && has_type(&object, "3DRef") {
            object = object.key("3DD")?;
        }
        (object.cos_type() == CosType::Stream && has_type(&object, "3D"))
            .then_some(Pd3dStream { object })
    }
}

#[derive(Debug, Clone)]
pub struct Pd3dStream {
    object: CosObject,
}

impl Pd3dStream {
    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn subtype(&self) -> Option<String> {
        self.object.name_key_string_value("Subtype")
    }
}
