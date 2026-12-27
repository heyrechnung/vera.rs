// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: FontProgram.java

use std::collections::BTreeSet;
use std::fmt;

use vera_parser::{Error, Result};

use crate::cff::CffType1FontProgram;
use crate::truetype::TrueTypeFontProgram;

/// An embedded font program after `parseFont()`.
///
/// Parsing never drops the program: `glyph_name`, and `contains_code` of a
/// TrueType program, are also called after a failure. The other queries of a
/// program that is not parsed are runtime errors.
///
/// [`parse_error`](Self::parse_error) is what the first font that uses the
/// program sees. Fonts that find the program in the cache only ask for
/// [`is_successful_parsing`](Self::is_successful_parsing), which can be true
/// despite an error.
pub trait FontProgram: fmt::Debug + Send + Sync {
    /// The exception thrown by the first `parseFont()`.
    fn parse_error(&self) -> Option<&Error>;

    fn is_successful_parsing(&self) -> bool;

    /// `getWidth(int)`: -1 if the glyph is not found.
    fn width(&self, code: i32) -> Result<f32>;

    /// `getWidth(String)`: -1 if the glyph is not found.
    fn glyph_width(&self, glyph_name: &str) -> Result<f32>;

    fn contains_code(&self, code: i32) -> Result<bool>;

    fn contains_glyph(&self, glyph_name: &str) -> Result<bool>;

    fn contains_cid(&self, cid: i32) -> Result<bool>;

    fn glyph_name(&self, code: i32) -> Result<Option<&str>>;

    /// `getCIDList()` in ascending order. Java returns the order of a `HashMap`.
    fn cid_list(&self) -> Result<Vec<i32>>;

    /// `getCharSet()` of the Type 1 program inside this program. A program
    /// without glyph names is a `ClassCastException` in Java.
    fn char_set(&self) -> Result<BTreeSet<&str>> {
        Err(Error::runtime("Font program has no glyph names"))
    }

    /// The TrueType program, also if it is part of an OpenType program.
    fn as_true_type(&self) -> Option<&TrueTypeFontProgram> {
        None
    }

    /// `CFFType1FontProgram.getCFFType1`
    fn as_cff_type1(&self) -> Option<&CffType1FontProgram> {
        None
    }
}

/// What font programs need from the CMap of a Type 0 font.
pub trait CidMapping: fmt::Debug + Send + Sync {
    /// `CMap.toCID`: 0 if the code is not mapped.
    fn to_cid(&self, code: i32) -> i32;

    /// `CMap.containsCode`
    fn contains_code(&self, code: i32) -> bool;
}

/// A query that Java answers with a `NullPointerException`.
pub(crate) fn not_parsed() -> Error {
    Error::runtime("Font program is not parsed")
}
