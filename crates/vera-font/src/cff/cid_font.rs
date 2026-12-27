// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CFFCIDFontProgram.java

use std::collections::BTreeMap;
use std::sync::Arc;

use vera_parser::{Error, Result};

use super::dict::{DictKind, DictParser};
use super::index::CffIndex;
use super::program::CffFile;
use super::widths::{CharStrings, CharStringsWidths, DEFAULT_FONT_MATRIX, FontDict};
use crate::input::{Fault, FontInput, Parsed};
use crate::program::{CidMapping, FontProgram};

/// CID-keyed font of a CFF file.
#[derive(Debug)]
pub(super) struct CffCidFont {
    cmap: Option<Arc<dyn CidMapping>>,
    char_set: CidCharSet,
    widths: CharStringsWidths,
}

#[derive(Debug)]
struct CidCharSet {
    gids: BTreeMap<i32, i32>,
    /// The format is unknown. CIDs are glyph IDs then.
    is_default: bool,
}

impl CffCidFont {
    pub fn parse(file: &CffFile, cmap: Option<Arc<dyn CidMapping>>) -> Parsed<Self> {
        let mut parser = DictParser::new(file.source.clone(), &file.strings, DictKind::Cid);
        parser.read_top_dict(file.top_dict_start, file.top_dict_end)?;

        parser.input.seek(parser.char_strings_offset)?;
        let char_strings = CffIndex::read(&mut parser.input)?;
        let glyph_count = char_strings.len();

        // offset 0 is not a predefined charset here, the file header is read
        parser.input.seek(parser.char_set_offset)?;
        let char_set = read_char_set(&mut parser.input, glyph_count as i32)?;

        parser.input.seek(parser.fd_select_offset)?;
        let fd_select = read_fd_select(&mut parser.input, glyph_count)
            .map_err(|fault| fault.index_to_io("Can't parse FDSelect in CFF file"))?;

        let font_dicts = read_font_dicts(&mut parser)?;

        let mut widths = CharStringsWidths::new(
            CharStrings::new(char_strings, parser.char_strings_offset),
            parser.char_string_type,
            file.global_subrs.clone(),
            font_dicts,
            Some(fd_select),
        );
        if file.is_subset {
            widths.read_subset()?;
        }
        Ok(CffCidFont {
            cmap,
            char_set,
            widths,
        })
    }

    fn cmap(&self) -> Result<&dyn CidMapping> {
        self.cmap
            .as_deref()
            .ok_or_else(|| Error::runtime("CID-keyed CFF font has no CMap"))
    }
}

fn read_char_set(input: &mut FontInput, glyph_count: i32) -> Parsed<CidCharSet> {
    let mut gids = BTreeMap::from([(0, 0)]);
    let format = input.u8()?;
    match format {
        0 => {
            for gid in 1..glyph_count {
                gids.insert(input.u16()?.into(), gid);
            }
        }
        1 | 2 => {
            let mut gid = 1;
            while gid < glyph_count {
                let first = i32::from(input.u16()?);
                let left = match format {
                    1 => input.u8()?.into(),
                    _ => input.u16()?,
                };
                let count = (i32::from(left) + 1).min(glyph_count - gid);
                gids.extend((first..first + count).zip(gid..));
                gid += count;
            }
        }
        _ => {}
    }
    Ok(CidCharSet {
        gids,
        is_default: format > 2,
    })
}

fn read_fd_select(input: &mut FontInput, glyph_count: usize) -> Parsed<Vec<u8>> {
    let mut fd_select = vec![0; glyph_count];
    match input.u8()? {
        0 => {
            for fd in &mut fd_select {
                *fd = input.u8()?;
            }
        }
        3 => {
            let range_count = input.u16()?;
            let mut first = usize::from(input.u16()?);
            for _ in 0..range_count {
                let fd = input.u8()?;
                let end = usize::from(input.u16()?);
                if let Some(range) = fd_select.get_mut(first..end.min(glyph_count)) {
                    range.fill(fd);
                }
                first = end;
            }
        }
        _ => return Err(Fault::io("Can't parse format of FDSelect in CFF file")),
    }
    Ok(fd_select)
}

/// Offsets and `Subrs` that a Font DICT does not set are those of the
/// previous one.
fn read_font_dicts(parser: &mut DictParser<'_>) -> Parsed<Vec<FontDict>> {
    parser.input.seek(parser.fd_array_offset)?;
    let index = CffIndex::read(&mut parser.input)?;
    let top_matrix = parser.font_matrix;
    let mut font_dicts = Vec::new();
    for item in 0..index.len() {
        let start = parser.fd_array_offset.wrapping_add(index.position(item));
        let end = parser
            .fd_array_offset
            .wrapping_add(index.position(item + 1));
        parser.font_matrix = None;
        parser.read_top_dict(start, end)?;
        parser.nominal_width = 0;
        parser.default_width = 0;
        parser.read_private_dict()?;
        let (local_subrs, bias) = parser.read_local_subrs()?;
        font_dicts.push(FontDict {
            font_matrix: match (top_matrix, parser.font_matrix) {
                (Some(top), Some(own)) => multiply(top, own),
                (Some(matrix), None) | (None, Some(matrix)) => matrix,
                (None, None) => DEFAULT_FONT_MATRIX,
            },
            local_subrs,
            bias,
            default_width: parser.default_width,
            nominal_width: parser.nominal_width,
        });
    }
    Ok(font_dicts)
}

fn multiply(a: [f32; 6], b: [f32; 6]) -> [f32; 6] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

impl FontProgram for CffCidFont {
    fn parse_error(&self) -> Option<&Error> {
        None
    }

    fn is_successful_parsing(&self) -> bool {
        true
    }

    fn width(&self, code: i32) -> Result<f32> {
        let cid = self.cmap()?.to_cid(code);
        let gid = if self.char_set.is_default {
            cid
        } else {
            match self.char_set.gids.get(&cid) {
                Some(gid) => *gid,
                None => return Ok(-1.0),
            }
        };
        Ok(self.widths.width(gid)?)
    }

    fn glyph_width(&self, _glyph_name: &str) -> Result<f32> {
        Ok(0.0)
    }

    fn contains_code(&self, code: i32) -> Result<bool> {
        let cmap = self.cmap()?;
        Ok(cmap.contains_code(code) && self.contains_cid(cmap.to_cid(code))?)
    }

    fn contains_glyph(&self, _glyph_name: &str) -> Result<bool> {
        Ok(false)
    }

    fn contains_cid(&self, cid: i32) -> Result<bool> {
        Ok(self.char_set.gids.get(&cid).is_some_and(|gid| *gid != 0))
    }

    fn glyph_name(&self, _code: i32) -> Result<Option<&str>> {
        Ok(None)
    }

    fn cid_list(&self) -> Result<Vec<i32>> {
        Ok(self.char_set.gids.keys().copied().collect())
    }
}
