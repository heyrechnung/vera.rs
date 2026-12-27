// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CFFType1FontProgram.java

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use vera_parser::limits::Memory;
use vera_parser::{Error, Result};

use super::charstring::PaddedBytes;
use super::dict::{DictKind, DictParser, string_by_sid};
use super::index::CffIndex;
use super::program::CffFile;
use super::widths::{CharStrings, CharStringsWidths, DEFAULT_FONT_MATRIX, FontDict};
use crate::input::{Fault, FontInput, Parsed};
use crate::program::{CidMapping, FontProgram, not_parsed};
use crate::tables::{
    CFF_EXPERT_CHARSET, CFF_EXPERT_ENCODING, CFF_EXPERT_SUBSET_CHARSET, CFF_ISO_ADOBE_CHARSET,
    CFF_STANDARD_ENCODING, CFF_STANDARD_STRINGS,
};

const NOTDEF: &str = ".notdef";

/// Estimated bytes of a glyph name besides its text.
const NAME_BYTES: usize = 100;

/// Font of a CFF file whose glyphs have names.
///
/// `width`, `contains_code` and `glyph_name` work with glyph 1 for codes that
/// the encoding of the font does not contain.
#[derive(Debug)]
pub struct CffType1FontProgram {
    cmap: Option<Arc<dyn CidMapping>>,
    encoding: Encoding,
    char_set: Option<CharSet>,
    widths: Option<CharStringsWidths>,
}

#[derive(Debug)]
enum Encoding {
    Standard,
    Expert,
    /// Glyph ID minus 1 for each code.
    Custom(Box<[i32; 256]>),
}

/// Kept even if reading it fails halfway.
#[derive(Debug, Default)]
struct CharSet {
    gids: HashMap<Arc<str>, i32>,
    names: Vec<Arc<str>>,
    memory: Memory,
}

impl CffType1FontProgram {
    pub(super) fn new(cmap: Option<Arc<dyn CidMapping>>) -> Self {
        CffType1FontProgram {
            cmap,
            encoding: Encoding::Custom(Box::new([0; 256])),
            char_set: None,
            widths: None,
        }
    }

    pub(super) fn parse_font(&mut self, file: &CffFile) -> Parsed<()> {
        let mut parser = DictParser::new(file.source.clone(), &file.strings, DictKind::Type1);
        parser.read_top_dict(file.top_dict_start, file.top_dict_end)?;
        parser.read_private_dict()?;
        let (local_subrs, bias) = parser.read_local_subrs()?;

        parser.input.seek(parser.char_strings_offset)?;
        let char_strings = CffIndex::read(&mut parser.input)?;

        parser.input.seek(parser.encoding_offset)?;
        match (parser.encoding_offset, &mut self.encoding) {
            (0, encoding) => *encoding = Encoding::Standard,
            (1, encoding) => *encoding = Encoding::Expert,
            (_, Encoding::Custom(gids)) => read_encoding(&mut parser.input, gids)?,
            _ => {}
        }

        parser.input.seek(parser.char_set_offset)?;
        let char_set = self.char_set.insert(CharSet {
            memory: Memory::new(file.source.budget()),
            ..CharSet::default()
        });
        char_set.read(
            &mut parser.input,
            parser.char_set_offset,
            &file.strings,
            char_strings.len(),
        )?;

        let font_dict = FontDict {
            font_matrix: parser.font_matrix.unwrap_or(DEFAULT_FONT_MATRIX),
            local_subrs,
            bias,
            default_width: parser.default_width,
            nominal_width: parser.nominal_width,
        };
        let mut widths = CharStringsWidths::new(
            CharStrings::new(char_strings, parser.char_strings_offset),
            parser.char_string_type,
            file.global_subrs.clone(),
            vec![font_dict],
            None,
        );
        if file.is_subset {
            widths.read_subset()?;
        }
        self.widths = Some(widths);
        Ok(())
    }

    /// `getWidthFromGID`
    pub fn width_from_gid(&self, gid: i32) -> Result<f32> {
        Ok(self.widths()?.width(gid)?)
    }

    /// `containsGID`
    pub fn contains_gid(&self, gid: i32) -> Result<bool> {
        let count = self.widths()?.char_strings.len();
        Ok(usize::try_from(gid).is_ok_and(|gid| gid < count))
    }

    fn widths(&self) -> Result<&CharStringsWidths> {
        self.widths.as_ref().ok_or_else(not_parsed)
    }

    fn names(&self) -> Result<&CharSet> {
        self.char_set.as_ref().ok_or_else(not_parsed)
    }

    /// `getWidthByGID`: an unknown glyph has the width of glyph 0.
    fn width_or_notdef(&self, gid: Option<i32>) -> Result<f32> {
        match gid {
            Some(gid) if self.contains_gid(gid)? => self.width_from_gid(gid),
            _ => self.width_from_gid(0),
        }
    }
}

/// `getGIDFromCharCode`
fn gid_of_code(encoding: &[i32; 256], code: i32) -> Option<i32> {
    encoding.get(usize::try_from(code).ok()?).map(|gid| gid + 1)
}

fn read_encoding(input: &mut FontInput, gids: &mut [i32; 256]) -> Parsed<()> {
    let format = input.u8()?;
    match format & 0x7F {
        0 => {
            for gid in 0..input.u8()?.into() {
                gids[usize::from(input.u8()?)] = gid;
            }
        }
        1 => {
            let mut gid = 0;
            for _ in 0..input.u8()? {
                let first = usize::from(input.u8()?);
                let left = usize::from(input.u8()?);
                for slot in gids.iter_mut().skip(first).take(left + 1) {
                    *slot = gid;
                    gid += 1;
                }
            }
        }
        _ => return Ok(()),
    }
    if format & 0x80 != 0 {
        for _ in 0..input.u8()? {
            let code = usize::from(input.u8()?);
            // a string ID, but it is used as a glyph ID
            gids[code] = input.u16()?.into();
        }
    }
    Ok(())
}

impl CharSet {
    fn read(
        &mut self,
        input: &mut FontInput,
        offset: i64,
        strings: &CffIndex,
        glyph_count: usize,
    ) -> Parsed<()> {
        let predefined: &[&str] = match offset {
            0 => &CFF_ISO_ADOBE_CHARSET,
            1 => &CFF_EXPERT_CHARSET,
            2 => &CFF_EXPERT_SUBSET_CHARSET,
            _ => {
                self.push(NOTDEF.into());
                let format = input.u8()?;
                return match format {
                    0 => self.read_names(input, strings, glyph_count),
                    1 | 2 => self
                        .read_ranges(input, strings, glyph_count, format)
                        .map_err(|fault| {
                            fault.index_to_io("Error in parsing ranges of CharString in CFF file")
                        }),
                    _ => Err(Fault::io("Can't process format of CharSet in CFF file")),
                };
            }
        };
        for name in predefined.iter().take(glyph_count) {
            self.push((*name).into());
        }
        if self.names.is_empty() {
            self.push(NOTDEF.into());
        }
        if glyph_count > predefined.len() {
            return Err(Fault::Index);
        }
        Ok(())
    }

    fn read_names(
        &mut self,
        input: &mut FontInput,
        strings: &CffIndex,
        glyph_count: usize,
    ) -> Parsed<()> {
        for _ in 1..glyph_count {
            let sid = input.u16()?;
            self.push_string(string_by_sid(strings, sid.into())?)?;
        }
        Ok(())
    }

    /// The last range can go on behind the last glyph.
    fn read_ranges(
        &mut self,
        input: &mut FontInput,
        strings: &CffIndex,
        glyph_count: usize,
        format: u8,
    ) -> Parsed<()> {
        while self.names.len() < glyph_count {
            let first = i32::from(input.u16()?);
            let left = match format {
                1 => input.u8()?.into(),
                _ => input.u16()?,
            };
            for sid in first..=first + i32::from(left) {
                self.push_string(string_by_sid(strings, sid)?)?;
            }
        }
        Ok(())
    }

    fn push_string(&mut self, string: PaddedBytes<'_>) -> Parsed<()> {
        // strings can overlap, the names can be larger than the file
        self.memory.add(NAME_BYTES + 2 * string.len())?;
        let name: String = string
            .bytes
            .iter()
            .map(|byte| char::from(*byte))
            .chain(std::iter::repeat_n('\0', string.padding))
            .collect();
        self.push(name.into());
        Ok(())
    }

    /// A name that occurs twice stands for the last glyph.
    fn push(&mut self, name: Arc<str>) {
        self.gids.insert(name.clone(), self.names.len() as i32);
        self.names.push(name);
    }
}

impl FontProgram for CffType1FontProgram {
    fn parse_error(&self) -> Option<&Error> {
        None
    }

    fn is_successful_parsing(&self) -> bool {
        self.widths.is_some()
    }

    fn width(&self, code: i32) -> Result<f32> {
        if let Some(cmap) = &self.cmap {
            let width = self.width_from_gid(cmap.to_cid(code))?;
            return if width == -1.0 {
                self.width_from_gid(0)
            } else {
                Ok(width)
            };
        }
        if let Encoding::Custom(encoding) = &self.encoding
            && let Some(gid) = gid_of_code(encoding, code)
        {
            return self.width_or_notdef(Some(gid));
        }
        self.glyph_width(self.glyph_name(code)?.unwrap_or(NOTDEF))
    }

    /// The width of glyph 0 for an unknown name, never -1 for that reason.
    fn glyph_width(&self, glyph_name: &str) -> Result<f32> {
        self.width_or_notdef(self.names()?.gids.get(glyph_name).copied())
    }

    fn contains_code(&self, code: i32) -> Result<bool> {
        self.contains_glyph(self.glyph_name(code)?.unwrap_or(NOTDEF))
    }

    fn contains_glyph(&self, glyph_name: &str) -> Result<bool> {
        Ok(self.names()?.gids.contains_key(glyph_name))
    }

    fn contains_cid(&self, _cid: i32) -> Result<bool> {
        Ok(false)
    }

    fn glyph_name(&self, code: i32) -> Result<Option<&str>> {
        let encoding = match &self.encoding {
            Encoding::Standard => &CFF_STANDARD_ENCODING,
            Encoding::Expert => &CFF_EXPERT_ENCODING,
            Encoding::Custom(encoding) => {
                let name = match gid_of_code(encoding, code) {
                    Some(gid) => self.names()?.names.get(gid as usize),
                    None => None,
                };
                return Ok(Some(name.map_or(NOTDEF, |name| name)));
            }
        };
        let name = usize::try_from(code)
            .ok()
            .and_then(|code| encoding.get(code))
            .and_then(|sid| CFF_STANDARD_STRINGS.get(usize::from(*sid)));
        Ok(Some(name.copied().unwrap_or(NOTDEF)))
    }

    fn cid_list(&self) -> Result<Vec<i32>> {
        Ok(Vec::new())
    }

    fn char_set(&self) -> Result<BTreeSet<&str>> {
        Ok(self.names()?.gids.keys().map(|name| &**name).collect())
    }

    fn as_cff_type1(&self) -> Option<&CffType1FontProgram> {
        Some(self)
    }
}
