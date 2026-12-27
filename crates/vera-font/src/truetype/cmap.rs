// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: TrueTypeCmapTable.java,
// TrueTypeCmapSubtable.java

use std::sync::Arc;

use vera_parser::limits::{Budget, Memory};

use crate::input::{FontInput, Parsed};

/// Bytes of an entry in a vector that grows.
const ENTRY_BYTES: usize = 24;

#[derive(Debug)]
pub(super) struct CmapTable {
    subtables: Vec<CmapSubtable>,
    _memory: Memory,
}

/// Formats 0, 4 and 6 are read, subtables of other formats stay empty.
#[derive(Debug)]
pub(super) struct CmapSubtable {
    platform_id: u16,
    encoding_id: u16,
    /// The code that was assigned first, not the lowest one.
    sample_code: Option<u32>,
    /// Code and glyph, sorted by code.
    mapping: Vec<(u32, u16)>,
}

impl CmapTable {
    pub fn read(input: &mut FontInput, offset: u32) -> Parsed<Self> {
        let offset = i64::from(offset);
        input.seek(offset)?;
        input.skip(2)?; // version
        let count = input.u16()?;
        let mut records = Vec::new();
        for _ in 0..count {
            records.push((input.u16()?, input.u16()?, input.u32()?));
        }
        let mut builder = MappingBuilder::new(input.source().budget());
        let mut subtables = Vec::new();
        for (platform_id, encoding_id, subtable_offset) in records {
            input.seek(offset + i64::from(subtable_offset))?;
            match input.u16()? {
                0 => read_byte_encoding(input, &mut builder)?,
                4 => read_segment_mapping(input, &mut builder)?,
                6 => read_trimmed_mapping(input, &mut builder)?,
                _ => {}
            }
            subtables.push(CmapSubtable {
                platform_id,
                encoding_id,
                sample_code: builder.sample_code.take(),
                mapping: builder.take_mapping()?,
            });
        }
        Ok(CmapTable {
            subtables,
            _memory: builder.memory,
        })
    }

    pub fn len(&self) -> usize {
        self.subtables.len()
    }

    /// `getCmapTable`: the first one if there are several.
    pub fn subtable(&self, platform_id: u16, encoding_id: u16) -> Option<&CmapSubtable> {
        self.subtables
            .iter()
            .find(|table| table.platform_id == platform_id && table.encoding_id == encoding_id)
    }

    /// `getGID`: the glyph in the first subtable that contains the code.
    pub fn gid(&self, code: i32) -> i32 {
        self.subtables
            .iter()
            .find_map(|table| table.lookup(code))
            .unwrap_or(0)
    }
}

impl CmapSubtable {
    pub fn sample_code(&self) -> Option<u32> {
        self.sample_code
    }

    /// The mapped glyph, which can be 0, or `None` if the code is not mapped.
    pub fn lookup(&self, code: i32) -> Option<i32> {
        let code = u32::try_from(code).ok()?;
        let index = self.mapping.binary_search_by_key(&code, |entry| entry.0);
        self.mapping
            .get(index.ok()?)
            .map(|&(_, gid)| i32::from(gid))
    }

    /// `getGlyph`
    pub fn gid(&self, code: i32) -> i32 {
        self.lookup(code).unwrap_or(0)
    }
}

/// Collects the assignments of a subtable. The last one for a code counts.
struct MappingBuilder {
    sample_code: Option<u32>,
    /// Indexed by code, up to the highest code of all subtables so far.
    gids: Vec<Option<u16>>,
    assigned: Vec<u32>,
    memory: Memory,
}

impl MappingBuilder {
    fn new(budget: &Arc<Budget>) -> Self {
        MappingBuilder {
            sample_code: None,
            gids: Vec::new(),
            assigned: Vec::new(),
            memory: Memory::new(budget),
        }
    }

    fn put(&mut self, code: u32, gid: u16) -> Parsed<()> {
        // overlapping segments can assign a code again and again
        self.memory.budget().steps(1)?;
        self.sample_code.get_or_insert(code);
        let index = code as usize;
        if index >= self.gids.len() {
            self.gids.resize(index + 1, None);
        }
        if let Some(slot) = self.gids.get_mut(index)
            && slot.replace(gid).is_none()
        {
            self.assigned.push(code);
        }
        Ok(())
    }

    fn take_mapping(&mut self) -> Parsed<Vec<(u32, u16)>> {
        self.memory.add(self.assigned.len() * ENTRY_BYTES)?;
        self.assigned.sort_unstable();
        Ok(self
            .assigned
            .drain(..)
            .filter_map(|code| Some((code, self.gids.get_mut(code as usize)?.take()?)))
            .collect())
    }
}

fn read_byte_encoding(input: &mut FontInput, mapping: &mut MappingBuilder) -> Parsed<()> {
    input.skip(4)?; // length, version
    for code in 0..256 {
        mapping.put(code, input.u8()?.into())?;
    }
    Ok(())
}

fn read_trimmed_mapping(input: &mut FontInput, mapping: &mut MappingBuilder) -> Parsed<()> {
    input.skip(4)?; // length, version
    let first_code = u32::from(input.u16()?);
    let count = u32::from(input.u16()?);
    for index in 0..count {
        mapping.put(first_code + index, input.u16()?)?;
    }
    Ok(())
}

fn read_segment_mapping(input: &mut FontInput, mapping: &mut MappingBuilder) -> Parsed<()> {
    input.skip(4)?; // length, version
    let segment_count = usize::from(input.u16()? / 2);
    input.skip(6)?; // searchRange, entrySelector, rangeShift
    let end_codes = read_array(input, segment_count)?;
    input.skip(2)?; // reserved
    let start_codes = read_array(input, segment_count)?;
    let id_deltas = read_array(input, segment_count)?;
    let id_range_offsets = read_array(input, segment_count)?;
    let glyph_array = input.offset();

    let ranges = start_codes.into_iter().zip(end_codes);
    let glyphs = id_deltas.into_iter().zip(id_range_offsets);
    for (index, ((start, end), (delta, range_offset))) in ranges.zip(glyphs).enumerate() {
        if range_offset == 0 {
            for code in start..=end {
                mapping.put(code.into(), code.wrapping_add(delta))?;
            }
        } else if start != u16::MAX && end != u16::MAX {
            let segments_left = (segment_count - index) as i64;
            let first_glyph = i64::from(range_offset / 2) - segments_left;
            for code in start..=end {
                input.seek(glyph_array + (first_glyph + i64::from(code - start)) * 2)?;
                let gid = match input.u16()? {
                    0 => 0,
                    gid => gid.wrapping_add(delta),
                };
                mapping.put(code.into(), gid)?;
            }
        }
    }
    Ok(())
}

fn read_array(input: &mut FontInput, count: usize) -> Parsed<Vec<u16>> {
    let mut values = Vec::new();
    for _ in 0..count {
        values.push(input.u16()?);
    }
    Ok(values)
}
