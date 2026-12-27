// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CMap.java

//! CMaps: embedded ones, ToUnicode CMaps and the predefined ones.

mod builder;
mod code_conversion;
mod code_space;
mod parser;
mod predefined;
mod ranges;

use std::collections::{BTreeMap, HashSet};

use vera_parser::source::ByteSource;
use vera_parser::{Error, Result};

use crate::program::CidMapping;
use code_space::CodeSpace;
use ranges::{Cid, NotDefCid, RangeMap, UnicodeNumber};

pub use predefined::{predefined_cmap, predefined_cmap_names};

/// Estimated bytes of an entry, while the CMap is built and afterwards.
const ENTRY_BYTES: usize = 80;
/// Longest code in bytes.
const MAX_CODE_LENGTH: usize = 5;

/// A CMap that does not change any more, except through [`use_cmap`](Self::use_cmap).
///
/// The default is the empty CMap that veraPDF uses if a CMap cannot be parsed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CMap {
    name: Option<String>,
    registry: Option<String>,
    ordering: Option<String>,
    supplement: i32,
    w_mode: i32,
    max_cid: i32,
    code_spaces: Vec<CodeSpace>,
    /// `None` if the CMap has no code spaces of its own.
    shortest_code_space_length: Option<usize>,
    cids: RangeMap<Cid>,
    not_def_cids: RangeMap<NotDefCid>,
    unicode_chars: BTreeMap<i32, Box<str>>,
    unicode_ranges: RangeMap<UnicodeNumber>,
}

impl CMap {
    /// `CMapParser.parse()`. A `PostScriptException` is an [`Error::Io`]: after
    /// both the original goes on with an empty CMap.
    pub fn parse(source: ByteSource) -> Result<Self> {
        parser::parse(source)
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn registry(&self) -> Option<&str> {
        self.registry.as_deref()
    }

    pub fn ordering(&self) -> Option<&str> {
        self.ordering.as_deref()
    }

    pub fn supplement(&self) -> i32 {
        self.supplement
    }

    pub fn w_mode(&self) -> i32 {
        self.w_mode
    }

    /// `CMapFile.getMaxCID()`: not less than 0. Entries that later ones hide count too.
    pub fn max_cid(&self) -> i32 {
        self.max_cid
    }

    pub fn code_space_count(&self) -> usize {
        self.code_spaces.len()
    }

    /// Estimated size.
    pub fn memory_bytes(&self) -> usize {
        ENTRY_BYTES
            * (self.cids.as_slice().len()
                + self.not_def_cids.as_slice().len()
                + self.unicode_chars.len()
                + self.unicode_ranges.as_slice().len()
                + self.code_spaces.len())
    }

    /// 0 if the code is not mapped.
    pub fn to_cid(&self, code: i32) -> i32 {
        self.find_cid(code).unwrap_or(0)
    }

    pub fn contains_code(&self, code: i32) -> bool {
        self.find_cid(code).is_some()
    }

    fn find_cid(&self, code: i32) -> Option<i32> {
        self.cids
            .get(code)
            .map(|cid| cid.0)
            .or_else(|| self.not_def_cids.get(code).map(|cid| cid.0))
    }

    /// `getUnicode(int)`
    pub fn to_unicode(&self, code: i32) -> Option<String> {
        match self.unicode_chars.get(&code) {
            Some(text) => Some(text.to_string()),
            None => self.unicode_ranges.get(code).map(UnicodeNumber::text),
        }
    }

    /// `getCodeFromStream(InputStream)`: reads one code from the start of
    /// `input`. Bytes behind the end count as 0xFF. A code outside of all code
    /// spaces is 0.
    pub fn code_from_stream(&self, input: &mut &[u8]) -> Result<i32> {
        let mut code = [0; MAX_CODE_LENGTH];
        let mut shortest_match = self.shortest_code_space_length;
        for length in 1..=MAX_CODE_LENGTH {
            code[length - 1] = read_byte(input);
            let code = &code[..length];
            if self.code_spaces.iter().any(|space| space.contains(code)) {
                let number = number_from_bytes(code) as i32;
                if number != -1 {
                    return Ok(number);
                }
            }
            let next_match = self.shortest_partial_match(code);
            if next_match.is_none() && !self.code_spaces.is_empty() {
                skip_code(input, shortest_match, length)?;
                return Ok(0);
            }
            shortest_match = next_match;
        }
        Ok(0)
    }

    /// Length of the shortest code space that starts with `code`. An exception
    /// in the original ends the search early.
    fn shortest_partial_match(&self, code: &[u8]) -> Option<usize> {
        self.code_spaces
            .iter()
            .map_while(|space| {
                let matches = space.is_partial_match(code).ok()?;
                Some(matches.then_some(space.length()))
            })
            .flatten()
            .min()
    }

    /// `useCMap(CMap)`: takes over the code spaces and mappings of another
    /// CMap, but neither its `bfrange` entries nor its writing mode. Its `bfchar`
    /// entries replace those of this CMap, all other entries come after them.
    pub fn use_cmap(&mut self, other: &CMap) {
        self.cids = first_wins(&self.cids, &other.cids);
        self.not_def_cids = first_wins(&self.not_def_cids, &other.not_def_cids);
        self.max_cid = self.max_cid.max(other.max_cid);
        self.unicode_chars.extend(
            other
                .unicode_chars
                .iter()
                .map(|(code, text)| (*code, text.clone())),
        );
        add_code_spaces(&mut self.code_spaces, &other.code_spaces);
    }
}

impl CidMapping for CMap {
    fn to_cid(&self, code: i32) -> i32 {
        CMap::to_cid(self, code)
    }

    fn contains_code(&self, code: i32) -> bool {
        CMap::contains_code(self, code)
    }
}

fn first_wins<V: ranges::RangeValue>(first: &RangeMap<V>, second: &RangeMap<V>) -> RangeMap<V> {
    RangeMap::new([first.as_slice(), second.as_slice()].concat())
}

/// `addAll` without the code spaces that are in the list already. A second one
/// has no effect.
fn add_code_spaces(code_spaces: &mut Vec<CodeSpace>, other: &[CodeSpace]) {
    let known: HashSet<&CodeSpace> = code_spaces.iter().collect();
    let new: Vec<_> = other
        .iter()
        .filter(|space| !known.contains(space))
        .cloned()
        .collect();
    code_spaces.extend(new);
}

fn read_byte(input: &mut &[u8]) -> u8 {
    match input {
        [first, rest @ ..] => {
            let byte = *first;
            *input = rest;
            byte
        }
        [] => 0xFF,
    }
}

/// Reads the rest of an unknown code of `code_length` bytes. The original
/// copies it into an array of five bytes.
fn skip_code(input: &mut &[u8], code_length: Option<usize>, bytes_read: usize) -> Result<()> {
    let Some(code_length) = code_length else {
        // 36 predefined CMaps inherit all code spaces, the original
        // allocates an array of 2^31 - 2 bytes here
        return Err(Error::Limit("length of a code outside of all code spaces"));
    };
    let rest = code_length
        .checked_sub(bytes_read)
        .ok_or_else(|| Error::runtime("Negative length of a code"))?;
    *input = input.get(rest..).unwrap_or_default();
    if rest > MAX_CODE_LENGTH {
        return Err(Error::runtime("Code is too long"));
    }
    Ok(())
}

/// `CMapParser.numberFromBytes(byte[])`
fn number_from_bytes(bytes: &[u8]) -> i64 {
    bytes
        .iter()
        .rev()
        .zip(0u32..)
        .fold(0, |number, (byte, position)| {
            number.wrapping_add(i64::from(*byte).wrapping_shl(position.wrapping_mul(8)))
        })
}
