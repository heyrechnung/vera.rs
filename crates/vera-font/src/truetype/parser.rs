// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: TrueTypeFontParser.java,
// TrueTypeHeadTable.java, TrueTypeHheaTable.java, TrueTypeHmtxTable.java,
// TrueTypeMaxpTable.java, BaseTrueTypeProgram.java

use vera_parser::source::ByteSource;
use vera_parser::{Error, Result};

use super::cmap::CmapTable;
use super::post::PostTable;
use crate::input::{Fault, FontInput, Parsed};

const DEFAULT_UNITS_PER_EM: u16 = 2048;

/// The values that queries need from a TrueType file.
#[derive(Debug)]
pub(super) struct TrueTypeTables {
    /// Advance widths in 1/1000 em, infinite or NaN if `unitsPerEm` is 0.
    pub widths: Vec<f32>,
    pub num_glyphs: i32,
    pub cmap: Option<CmapTable>,
    pub post: Option<PostTable>,
}

#[derive(Default)]
struct TableOffsets {
    head: Option<u32>,
    hhea: Option<u32>,
    hmtx: Option<u32>,
    cmap: Option<u32>,
    maxp: Option<u32>,
    /// Offset and length.
    post: Option<(u32, u32)>,
}

impl TrueTypeTables {
    pub fn parse(source: ByteSource) -> Result<Self> {
        let mut input = FontInput::new(source);
        let offsets = read_table_directory(&mut input)?;
        Ok(read_tables(&mut input, &offsets)?)
    }

    /// `getWidthWithCheck`
    pub fn width(&self, gid: i32) -> Result<f32> {
        let index = usize::try_from(gid).map_err(|_| Error::runtime("Glyph ID is negative"))?;
        let width = match (self.widths.get(index), self.widths.as_slice()) {
            (Some(width), _) => *width,
            (None, []) => 0.0,
            (None, [.., last]) if gid < self.num_glyphs => *last,
            (None, [first, ..]) => *first,
        };
        Ok(width)
    }
}

fn read_table_directory(input: &mut FontInput) -> Parsed<TableOffsets> {
    let mut offsets = TableOffsets::default();
    input.skip(4)?; // version
    let num_tables = input.u16()?;
    input.skip(6)?;
    for _ in 0..num_tables {
        let name = input.u32()?.to_be_bytes();
        input.u32()?; // checksum
        let offset = input.u32()?;
        let length = input.u32()?;
        match &name {
            b"head" => offsets.head = Some(offset),
            b"hhea" => offsets.hhea = Some(offset),
            b"hmtx" => offsets.hmtx = Some(offset),
            b"cmap" => offsets.cmap = Some(offset),
            b"maxp" => offsets.maxp = Some(offset),
            b"post" => offsets.post = Some((offset, length)),
            _ => {}
        }
    }
    Ok(offsets)
}

fn read_tables(input: &mut FontInput, offsets: &TableOffsets) -> Parsed<TrueTypeTables> {
    let units_per_em = match offsets.head {
        Some(offset) => read_u16_at(input, offset, 18)?,
        None => DEFAULT_UNITS_PER_EM,
    };
    let Some(hhea) = offsets.hhea else {
        return Err(Fault::io("True type font doesn't contain hhea table."));
    };
    let number_of_h_metrics = read_number_of_h_metrics(input, hhea)?;
    let Some(hmtx) = offsets.hmtx else {
        return Err(Fault::io("True type font doesn't contain hmtx table."));
    };
    let widths = read_widths(input, hmtx, number_of_h_metrics, units_per_em)?;
    let cmap = match offsets.cmap {
        Some(offset) => Some(CmapTable::read(input, offset)?),
        None => None,
    };
    let num_glyphs = match offsets.maxp {
        Some(offset) => read_u16_at(input, offset, 4)?,
        None => number_of_h_metrics,
    };
    let post = match offsets.post {
        Some((offset, length)) => Some(PostTable::read(input, offset, length, num_glyphs)?),
        None => None,
    };
    Ok(TrueTypeTables {
        widths,
        num_glyphs: num_glyphs.into(),
        cmap,
        post,
    })
}

fn read_u16_at(input: &mut FontInput, table: u32, offset: usize) -> Parsed<u16> {
    input.seek(table.into())?;
    input.skip(offset)?;
    input.u16()
}

fn read_number_of_h_metrics(input: &mut FontInput, table: u32) -> Parsed<u16> {
    input.seek(table.into())?;
    input.skip(4)?; // version
    input.u16()?; // ascender
    input.u16()?; // descender
    input.skip(26)?;
    input.u16()
}

fn read_widths(
    input: &mut FontInput,
    table: u32,
    count: u16,
    units_per_em: u16,
) -> Parsed<Vec<f32>> {
    let quotient = 1000.0 / f32::from(units_per_em);
    let mut widths = Vec::new();
    input.seek(table.into())?;
    for _ in 0..count {
        widths.push(f32::from(input.u16()?) * quotient);
        input.skip(2)?; // left side bearing
    }
    Ok(widths)
}
