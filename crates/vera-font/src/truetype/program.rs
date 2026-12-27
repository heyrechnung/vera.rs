// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: TrueTypeFontProgram.java,
// BaseTrueTypeProgram.java

use std::collections::BTreeMap;

use vera_parser::source::ByteSource;
use vera_parser::{Error, Result};

use super::parser::TrueTypeTables;
use crate::program::{FontProgram, not_parsed};
use crate::tables::{
    MAC_EXPERT_ENCODING, MAC_ROMAN_ENCODING, STANDARD_ENCODING, WIN_ANSI_ENCODING, agl_lookup,
    mac_os_roman_code,
};

const NOTDEF: &str = ".notdef";

/// `Encoding` of the font dictionary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrueTypeEncoding {
    /// `getDirectBase()` is null.
    Absent,
    Name(String),
    Dictionary {
        /// `None` if the entry is missing or not a name.
        base_encoding: Option<String>,
        /// Result of `PDFont.getDifferencesFromCosEncoding`.
        differences: BTreeMap<i32, String>,
    },
    /// An object of another type.
    Invalid,
}

/// TrueType program of a simple font.
#[derive(Debug)]
pub struct TrueTypeFontProgram {
    is_symbolic: bool,
    has_encoding: bool,
    /// `None` if the tables could not be read.
    tables: Option<TrueTypeTables>,
    /// Glyph name for each code. All names are missing after an error in the
    /// encoding.
    glyph_names: Option<Vec<Option<String>>>,
    error: Option<Error>,
}

impl TrueTypeFontProgram {
    /// An encoding that cannot be read is an error although
    /// `is_successful_parsing` is true afterwards.
    pub fn parse(source: ByteSource, is_symbolic: bool, encoding: TrueTypeEncoding) -> Self {
        let mut program = TrueTypeFontProgram {
            is_symbolic,
            has_encoding: encoding != TrueTypeEncoding::Absent,
            tables: None,
            glyph_names: None,
            error: None,
        };
        match TrueTypeTables::parse(source) {
            Ok(tables) => program.tables = Some(tables),
            Err(error) => {
                program.error = Some(error);
                return program;
            }
        }
        if program.uses_encoding() {
            let names = match glyph_names(encoding) {
                Ok(names) => names.into_iter().map(Some).collect(),
                Err(error) => {
                    program.error = Some(error);
                    vec![None; 256]
                }
            };
            program.glyph_names = Some(names);
        }
        program
    }

    pub fn is_symbolic(&self) -> bool {
        self.is_symbolic
    }

    /// `getNrOfCMaps`
    pub fn nr_of_cmaps(&self) -> usize {
        self.tables
            .as_ref()
            .and_then(|tables| tables.cmap.as_ref())
            .map_or(0, |cmap| cmap.len())
    }

    pub fn is_cmap_present(&self, platform_id: u16, encoding_id: u16) -> bool {
        self.tables
            .as_ref()
            .and_then(|tables| tables.cmap.as_ref()?.subtable(platform_id, encoding_id))
            .is_some()
    }

    fn uses_encoding(&self) -> bool {
        !self.is_symbolic && self.has_encoding
    }

    fn tables(&self) -> Result<&TrueTypeTables> {
        self.tables.as_ref().ok_or_else(not_parsed)
    }

    /// The outer `None` stands for a code outside of the encoding, the inner
    /// one for a missing name.
    fn encoded_name(&self, code: i32) -> Result<Option<Option<&str>>> {
        let Some(names) = &self.glyph_names else {
            return Ok(None);
        };
        let index = usize::try_from(code).map_err(|_| Error::runtime("Code is negative"))?;
        Ok(names.get(index).map(Option::as_deref))
    }

    /// `getWidth(String)`, also for a null name.
    fn width_of_name(&self, glyph_name: Option<&str>) -> Result<f32> {
        if !self.uses_encoding() {
            return Ok(-1.0);
        }
        let tables = self.tables()?;
        let is_mapped = self.nr_of_cmaps() != 0
            || glyph_name.is_some_and(|name| {
                tables
                    .post
                    .as_ref()
                    .is_some_and(|post| post.contains_glyph(name))
            });
        if is_mapped {
            tables.width(glyph_name.map_or(0, |name| tables.gid_of_name(name)))
        } else {
            Ok(-1.0)
        }
    }
}

impl TrueTypeTables {
    /// Looks into the cmaps (3,1) and (1,0), then into the `post` table.
    fn gid_of_name(&self, glyph_name: &str) -> i32 {
        match (self.gid_from_cmaps(glyph_name), &self.post) {
            (0, Some(post)) => post.gid(glyph_name),
            (gid, _) => gid,
        }
    }

    fn gid_from_cmaps(&self, glyph_name: &str) -> i32 {
        let Some(cmap) = &self.cmap else {
            return 0;
        };
        if let Some(subtable) = cmap.subtable(3, 1)
            && let Some(unicode) = agl_lookup(glyph_name)
        {
            let gid = subtable.gid(unicode.symbol_code() as i32);
            if gid != 0 {
                return gid;
            }
        }
        match (cmap.subtable(1, 0), mac_os_roman_code(glyph_name)) {
            (Some(subtable), Some(code)) => subtable.gid(code.into()),
            _ => 0,
        }
    }

    /// `getGIDFrom30` and `cMap30containsGlyph`: the high byte of the first
    /// assigned code is added to every code.
    fn lookup_symbolic(&self, code: i32) -> Option<i32> {
        let subtable = self.cmap.as_ref()?.subtable(3, 0)?;
        match subtable.sample_code()? & 0xFF00 {
            high_byte @ (0x0000 | 0xF000 | 0xF100 | 0xF200) => {
                subtable.lookup(code.wrapping_add(high_byte as i32))
            }
            _ => None,
        }
    }

    fn width_symbolic(&self, code: i32) -> Result<f32> {
        if let Some(gid) = self.lookup_symbolic(code)
            && gid != 0
        {
            return self.width(gid);
        }
        let Some(cmap) = &self.cmap else {
            return Ok(0.0);
        };
        self.width(match cmap.subtable(1, 0) {
            Some(subtable) => subtable.gid(code),
            None => cmap.gid(code),
        })
    }
}

impl FontProgram for TrueTypeFontProgram {
    fn parse_error(&self) -> Option<&Error> {
        self.error.as_ref()
    }

    fn is_successful_parsing(&self) -> bool {
        self.tables.is_some()
    }

    fn width(&self, code: i32) -> Result<f32> {
        if !self.uses_encoding() {
            return self.tables()?.width_symbolic(code);
        }
        let width = self.width_of_name(self.encoded_name(code)?.unwrap_or(Some(NOTDEF)))?;
        if width != -1.0 {
            return Ok(width);
        }
        let tables = self.tables()?;
        match &tables.cmap {
            Some(cmap) => tables.width(cmap.gid(code)),
            None => Ok(0.0),
        }
    }

    fn glyph_width(&self, glyph_name: &str) -> Result<f32> {
        self.width_of_name(Some(glyph_name))
    }

    /// With a (3,0) cmap the (1,0) cmap is not used, unlike in `width`.
    fn contains_code(&self, code: i32) -> Result<bool> {
        if self.uses_encoding() {
            return match self.encoded_name(code)?.unwrap_or(Some(NOTDEF)) {
                None | Some(NOTDEF) => Ok(false),
                Some(name) => {
                    let tables = self.tables()?;
                    let gid = tables.gid_of_name(name);
                    Ok(gid > 0 && gid < tables.num_glyphs)
                }
            };
        }
        let tables = self.tables()?;
        let gid = if self.is_cmap_present(3, 0) {
            tables.lookup_symbolic(code)
        } else {
            tables
                .cmap
                .as_ref()
                .and_then(|cmap| cmap.subtable(1, 0)?.lookup(code))
        };
        Ok(gid.is_some_and(|gid| gid != 0))
    }

    /// Ignores the `post` table, so it is true for nearly every name.
    fn contains_glyph(&self, glyph_name: &str) -> Result<bool> {
        if !self.uses_encoding() {
            return Ok(false);
        }
        let tables = self.tables()?;
        Ok(tables.gid_from_cmaps(glyph_name) < tables.num_glyphs)
    }

    fn contains_cid(&self, _cid: i32) -> Result<bool> {
        Ok(false)
    }

    /// A space stands for "do not check `toUnicode`".
    fn glyph_name(&self, code: i32) -> Result<Option<&str>> {
        if !self.uses_encoding() {
            return Ok(Some(" "));
        }
        Ok(self.encoded_name(code)?.flatten())
    }

    fn cid_list(&self) -> Result<Vec<i32>> {
        Ok(Vec::new())
    }

    fn as_true_type(&self) -> Option<&TrueTypeFontProgram> {
        Some(self)
    }
}

/// `createCIDToNameTable`
fn glyph_names(encoding: TrueTypeEncoding) -> Result<Vec<String>> {
    let invalid = || Error::io("Error in reading /Encoding entry in font dictionary");
    let (base, differences) = match encoding {
        TrueTypeEncoding::Name(name) => match name.as_str() {
            "MacRomanEncoding" => return Ok(MAC_ROMAN_ENCODING.map(str::to_owned).to_vec()),
            "WinAnsiEncoding" => return Ok(WIN_ANSI_ENCODING.map(str::to_owned).to_vec()),
            _ => return Err(invalid()),
        },
        TrueTypeEncoding::Dictionary {
            base_encoding,
            differences,
        } => {
            let base = match base_encoding.as_deref() {
                Some("WinAnsiEncoding") => &WIN_ANSI_ENCODING,
                Some("MacRomanEncoding") => &MAC_ROMAN_ENCODING,
                Some("MacExpertEncoding") => &MAC_EXPERT_ENCODING,
                _ => &STANDARD_ENCODING,
            };
            (base, differences)
        }
        TrueTypeEncoding::Absent | TrueTypeEncoding::Invalid => return Err(invalid()),
    };
    let mut names = base.map(str::to_owned).to_vec();
    for (code, name) in differences {
        let code = usize::try_from(code)
            .map_err(|_| Error::runtime("Code in /Differences is negative"))?;
        if let Some(slot) = names.get_mut(code) {
            *slot = name;
        }
    }
    for (name, standard_name) in names.iter_mut().zip(STANDARD_ENCODING) {
        if name == NOTDEF {
            *name = standard_name.to_owned();
        }
    }
    Ok(names)
}
