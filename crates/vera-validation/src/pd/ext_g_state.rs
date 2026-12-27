// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDExtGState.java

use vera_parser::Result;
use vera_parser::cos::{CosObject, CosType, Name};

use super::font::{FontCaches, PdFont};
use super::function::PdFunction;
use super::halftone::PdHalftone;

#[derive(Debug, Clone)]
pub struct PdExtGState {
    object: CosObject,
}

impl PdExtGState {
    pub fn new(object: CosObject) -> Self {
        PdExtGState { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// `OP`
    pub fn stroking_overprint_control(&self) -> Option<bool> {
        self.object.boolean_key("OP")
    }

    /// `op`, or `OP` if it is missing or not a boolean.
    pub fn non_stroking_overprint_control(&self) -> Option<bool> {
        self.object
            .boolean_key("op")
            .or_else(|| self.stroking_overprint_control())
    }

    pub fn overprint_mode(&self) -> Option<i64> {
        self.object.integer_key("OPM")
    }

    pub fn cos_smask(&self) -> Option<CosObject> {
        self.object.key("SMask")
    }

    pub fn cos_bm(&self) -> Option<CosObject> {
        self.object.key("BM")
    }

    /// `CA`, the alpha for stroking.
    pub fn stroking_alpha(&self) -> Option<CosObject> {
        self.object.key("CA")
    }

    /// `ca`, the alpha for everything else.
    pub fn non_stroking_alpha(&self) -> Option<CosObject> {
        self.object.key("ca")
    }

    pub fn rendering_intent_name(&self) -> Option<Name> {
        self.object.name_key("RI")
    }

    fn font_array_item(&self, index: usize) -> Option<CosObject> {
        let font = self.object.key("Font")?;
        (font.cos_type() == CosType::Array)
            .then(|| font.at(index))
            .flatten()
    }

    pub fn font_size(&self) -> Option<f64> {
        let size = self.font_array_item(1)?;
        size.cos_type().is_number().then(|| size.real()).flatten()
    }

    /// `getFont()`: a new object for each call.
    pub fn font(&self, caches: &mut FontCaches) -> Result<Option<PdFont>> {
        match self.font_array_item(0) {
            Some(font) => PdFont::create(&font, caches),
            None => Ok(None),
        }
    }

    pub fn halftone(&self) -> Option<PdHalftone> {
        let halftone = self.object.key("HT")?;
        matches!(
            halftone.cos_type(),
            CosType::Name | CosType::Dictionary | CosType::Stream
        )
        .then(|| PdHalftone::new(halftone))
    }

    /// `getTRFunctions()`
    pub fn tr_functions(&self) -> Result<Vec<PdFunction>> {
        self.functions("TR")
    }

    /// `getTR2Functions()`
    pub fn tr2_functions(&self) -> Result<Vec<PdFunction>> {
        self.functions("TR2")
    }

    /// Only a stream or an array of functions counts, not a dictionary.
    fn functions(&self, key: &str) -> Result<Vec<PdFunction>> {
        let functions = self.object.key(key).unwrap_or_default();
        if functions.cos_type() == CosType::Stream {
            return Ok(PdFunction::create(Some(&functions))?.into_iter().collect());
        }
        let functions = functions.direct_base();
        let items = functions.as_array().map_or(&[][..], |array| array.items());
        items
            .iter()
            .filter_map(|item| PdFunction::create(Some(item)).transpose())
            .collect()
    }
}
