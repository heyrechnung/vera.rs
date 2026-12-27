// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: TrueTypePostTable.java

use std::collections::HashMap;

use vera_parser::java::decode_latin1;

use crate::input::{Fault, FontInput, Parsed};
use crate::tables::MAC_INDEX_TO_GLYPH_NAME;

const FORMAT_2_0: u32 = 0x0002_0000;
const FORMAT_2_5: u32 = 0x0002_8000;

/// Glyph names of formats 2.0 and 2.5. Other formats have none here.
#[derive(Debug, Default)]
pub(super) struct PostTable {
    gids: HashMap<String, u16>,
}

impl PostTable {
    pub fn read(input: &mut FontInput, offset: u32, length: u32, num_glyphs: u16) -> Parsed<Self> {
        let mut table = PostTable::default();
        input.seek(offset.into())?;
        let mut format = [0; 4];
        input.read(&mut format)?;
        input.skip(28)?;
        match u32::from_be_bytes(format) {
            FORMAT_2_0 => table.read_format_2_0(input, i64::from(offset) + i64::from(length))?,
            FORMAT_2_5 => table
                .read_format_2_5(input, num_glyphs)
                .map_err(|fault| fault.index_to_io("Error in reading post table"))?,
            _ => {}
        }
        Ok(table)
    }

    /// The number of glyphs in this table wins over the one in `maxp`.
    fn read_format_2_0(&mut self, input: &mut FontInput, end: i64) -> Parsed<()> {
        let num_glyphs = input.u16()?;
        let mut indexes = Vec::new();
        for _ in 0..num_glyphs {
            indexes.push(usize::from(input.u16()?));
        }
        let mut names = Vec::new();
        while input.offset() < end {
            let mut name = vec![0; input.u8()?.into()];
            input.read(&mut name)?;
            // no index reaches further names
            if names.len() <= usize::from(u16::MAX) {
                names.push(name);
            }
        }
        for (gid, index) in (0..num_glyphs).zip(indexes) {
            if let Some(name) = MAC_INDEX_TO_GLYPH_NAME.get(index) {
                self.gids.insert((*name).to_owned(), gid);
            } else if let Some(name) = names.get(index - MAC_INDEX_TO_GLYPH_NAME.len()) {
                self.gids.insert(decode_latin1(name), gid);
            }
        }
        Ok(())
    }

    fn read_format_2_5(&mut self, input: &mut FontInput, num_glyphs: u16) -> Parsed<()> {
        for gid in 0..num_glyphs {
            let index = i32::from(gid) + i32::from(input.u8()? as i8);
            let name = usize::try_from(index)
                .ok()
                .and_then(|index| MAC_INDEX_TO_GLYPH_NAME.get(index))
                .ok_or(Fault::Index)?;
            self.gids.insert((*name).to_owned(), gid);
        }
        Ok(())
    }

    /// 0 if the name is not in the table.
    pub fn gid(&self, glyph_name: &str) -> i32 {
        self.gids.get(glyph_name).copied().unwrap_or(0).into()
    }

    pub fn contains_glyph(&self, glyph_name: &str) -> bool {
        self.gids.contains_key(glyph_name)
    }
}
