// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CMap.java, CIDInterval.java, SingleCIDMapping.java

use std::sync::Arc;

use vera_parser::Result;
use vera_parser::java::{decode_latin1, decode_utf16be};
use vera_parser::limits::{Budget, Memory};

use super::code_space::CodeSpace;
use super::ranges::{Cid, NotDefCid, Range, RangeMap, RangeValue, UnicodeNumber};
use super::{CMap, ENTRY_BYTES, add_code_spaces, number_from_bytes};

/// `-1` stands for "not mapped" in the original.
const NO_CID: i32 = -1;

/// Collects the entries of a CMap in the order of the file.
#[derive(Debug)]
pub(super) struct CMapBuilder {
    /// Everything that needs no reordering at the end.
    cmap: CMap,
    /// Own entries, the last one wins.
    cids: Vec<Range<Cid>>,
    /// Entries of other CMaps, the first one wins.
    used_cids: Vec<Range<Cid>>,
    not_def_cids: Vec<Range<NotDefCid>>,
    unicode_ranges: Vec<Range<UnicodeNumber>>,
    memory: Memory,
}

impl CMapBuilder {
    pub fn new(budget: &Arc<Budget>) -> Self {
        CMapBuilder {
            cmap: CMap::default(),
            cids: Vec::new(),
            used_cids: Vec::new(),
            not_def_cids: Vec::new(),
            unicode_ranges: Vec::new(),
            memory: Memory::new(budget),
        }
    }

    fn count_entries(&mut self, count: usize) -> Result<()> {
        self.memory.budget().steps(count as u64)?;
        self.memory.add(count * ENTRY_BYTES)
    }

    /// Leaves out a code space that overlaps another one.
    pub fn add_code_space(&mut self, begin: &[u8], end: &[u8]) -> Result<()> {
        let code_space = CodeSpace::new(begin, end);
        // compared with all others
        let count = self.cmap.code_spaces.len() as u64;
        self.memory.budget().steps(1 + count)?;
        self.count_entries(1)?;
        let code_spaces = &mut self.cmap.code_spaces;
        if code_spaces.iter().any(|other| other.overlaps(&code_space)) {
            return Ok(());
        }
        code_spaces.push(code_space);
        let shortest = &mut self.cmap.shortest_code_space_length;
        *shortest = Some(shortest.map_or(begin.len(), |length| length.min(begin.len())));
        Ok(())
    }

    pub fn add_cid_range(&mut self, start: i32, end: i32, cid: i32) -> Result<()> {
        let max_cid = cid.wrapping_add(end).wrapping_sub(start);
        self.cmap.max_cid = self.cmap.max_cid.max(max_cid);
        self.count_entries(1)?;
        // the code that would get the CID -1 is not mapped
        let hole = i64::from(start) + i64::from(NO_CID.wrapping_sub(cid) as u32);
        let Some(hole) = i32::try_from(hole).ok().filter(|hole| *hole <= end) else {
            self.cids.push(Range {
                start,
                end,
                value: Cid(cid),
            });
            return Ok(());
        };
        if hole > start {
            self.cids.push(Range {
                start,
                end: hole - 1,
                value: Cid(cid),
            });
        }
        if hole < end {
            self.cids.push(Range {
                start: hole + 1,
                end,
                value: Cid(0),
            });
        }
        Ok(())
    }

    pub fn add_not_def_range(&mut self, start: i32, end: i32, cid: i32) -> Result<()> {
        if cid != NO_CID {
            self.not_def_cids.push(Range {
                start,
                end,
                value: NotDefCid(cid),
            });
        }
        self.count_entries(1)
    }

    pub fn add_unicode_char(&mut self, code: i32, text: String) -> Result<()> {
        self.cmap.unicode_chars.insert(code, text.into());
        self.count_entries(1)
    }

    /// `first` is the text of the first code. It must not be empty.
    pub fn add_unicode_range(&mut self, begin: i64, end: i64, first: &[u8]) -> Result<()> {
        let value = UnicodeNumber {
            length: first.len(),
            number: number_from_bytes(first),
        };
        let first_code = begin.max(i32::MIN.into());
        if let (Ok(start), Ok(end)) = (
            i32::try_from(first_code),
            i32::try_from(end.min(i32::MAX.into())),
        ) {
            let value = value.advance(first_code.wrapping_sub(begin));
            self.unicode_ranges.push(Range { start, end, value });
        }
        self.count_entries(1)
    }

    pub fn use_cmap(&mut self, other: &CMap) -> Result<()> {
        self.count_entries(
            other.cids.as_slice().len()
                + other.not_def_cids.as_slice().len()
                + other.unicode_chars.len()
                + other.code_spaces.len(),
        )?;
        self.used_cids.extend_from_slice(other.cids.as_slice());
        self.not_def_cids
            .extend_from_slice(other.not_def_cids.as_slice());
        self.cmap.max_cid = self.cmap.max_cid.max(other.max_cid);
        for (code, text) in &other.unicode_chars {
            self.cmap.unicode_chars.insert(*code, text.clone());
        }
        add_code_spaces(&mut self.cmap.code_spaces, &other.code_spaces);
        Ok(())
    }

    pub fn set_name(&mut self, name: Option<String>) {
        self.cmap.name = name;
    }

    pub fn set_registry(&mut self, registry: Option<String>) {
        self.cmap.registry = registry;
    }

    pub fn set_ordering(&mut self, ordering: Option<String>) {
        self.cmap.ordering = ordering;
    }

    pub fn set_supplement(&mut self, supplement: i32) {
        self.cmap.supplement = supplement;
    }

    pub fn set_w_mode(&mut self, w_mode: i32) {
        self.cmap.w_mode = w_mode;
    }

    pub fn build(mut self) -> CMap {
        self.cids.reverse();
        self.cids.append(&mut self.used_cids);
        CMap {
            cids: RangeMap::new(self.cids),
            not_def_cids: RangeMap::new(self.not_def_cids),
            unicode_ranges: RangeMap::new(self.unicode_ranges),
            ..self.cmap
        }
    }
}

/// Text of a `bfchar` entry.
pub(super) fn unicode_text(bytes: &[u8]) -> String {
    match bytes {
        [_] => decode_latin1(bytes),
        [0xFF, 0xFE] => '\u{FFFE}'.to_string(),
        _ => decode_utf16be(bytes),
    }
}
