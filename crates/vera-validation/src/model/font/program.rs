// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model
// GFFontProgram.java, GFTrueTypeFontProgram.java

use vera_font::truetype::TrueTypeFontProgram;
use vera_parser::{Error, Result};

use super::{FontContext, Links, ModelObject, ModelResult, Value, unknown_link, unknown_property};
use crate::pd::font::SharedProgram;

const TYPE: &str = "FontProgram";
const TRUE_TYPE: &str = "TrueTypeFontProgram";

pub(super) struct FontProgramObject {
    id: String,
}

impl FontProgramObject {
    pub fn new(font_id: &str) -> Self {
        FontProgramObject {
            id: format!("{font_id} font program"),
        }
    }
}

impl<C: FontContext> ModelObject<C> for FontProgramObject {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn id(&self) -> Option<String> {
        Some(self.id.clone())
    }

    fn property(&self, name: &str, _: &mut C) -> ModelResult<Value> {
        unknown_property(TYPE, name)
    }

    fn linked_objects(&self, link: &str, _: &mut C) -> Links<C> {
        unknown_link(TYPE, link)
    }
}

pub(super) struct TrueTypeProgramObject {
    program: SharedProgram,
}

impl TrueTypeProgramObject {
    /// Fails if the program is not a TrueType program.
    pub fn new(program: SharedProgram) -> Result<Self> {
        let object = TrueTypeProgramObject { program };
        object.true_type()?;
        Ok(object)
    }

    fn true_type(&self) -> Result<&TrueTypeFontProgram> {
        let program = self.program.as_true_type();
        program.ok_or_else(|| Error::runtime("Not a TrueType font program"))
    }
}

impl<C: FontContext> ModelObject<C> for TrueTypeProgramObject {
    fn object_type(&self) -> &'static str {
        TRUE_TYPE
    }

    fn property(&self, name: &str, _: &mut C) -> ModelResult<Value> {
        let program = self.true_type()?;
        Ok(match name {
            "isSymbolic" => Value::Boolean(program.is_symbolic()),
            "nrCmaps" => Value::Integer(program.nr_of_cmaps() as i64),
            "cmap30Present" => Value::Boolean(program.is_cmap_present(3, 0)),
            "cmap31Present" => Value::Boolean(program.is_cmap_present(3, 1)),
            "cmap10Present" => Value::Boolean(program.is_cmap_present(1, 0)),
            _ => return unknown_property(TRUE_TYPE, name),
        })
    }

    fn linked_objects(&self, link: &str, _: &mut C) -> Links<C> {
        unknown_link(TRUE_TYPE, link)
    }
}
