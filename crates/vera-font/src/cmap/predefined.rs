// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: PDCMap.java

//! The CMaps that `PDCMap.loadCMap` finds in the resources of the original.
//!
//! `build.rs` writes one table per CMap, compressed with Deflate. Numbers are
//! LEB128, signed ones with zigzag encoding, strings start with their length.
//!
//! 1. name of the CMap in `usecmap` or an empty string, registry, ordering
//! 2. supplement, writing mode
//! 3. number of code spaces, for each one its first and last code as strings
//! 4. `notdefrange` entries: number of entries, starts, lengths minus one, CIDs
//! 5. name of a similar CMap or an empty string, and for a name one byte for
//!    the [`CodeConversion`]
//! 6. `cidrange` and `cidchar` entries in the order of the file, as in 4
//! 7. `bfchar` entries, then `bfrange` entries: number of entries, starts,
//!    lengths minus one, text lengths, texts of two bytes, all other texts
//!
//! Starts are differences from the code behind the previous entry. CIDs and
//! texts of two bytes are 16 bit differences from the value behind the previous
//! entry, or from the CID in the similar CMap if it maps the first code. All
//! low bytes come before all high bytes.

use std::sync::OnceLock;

use super::CMap;
use vera_parser::Limits;
use vera_parser::limits::Budget;

use super::builder::{CMapBuilder, unicode_text};
use super::code_conversion::CodeConversion;

include!(concat!(env!("OUT_DIR"), "/cmaps.rs"));

struct PredefinedCMap {
    name: &'static str,
    size: usize,
    compressed: &'static [u8],
    decoded: OnceLock<Option<CMap>>,
}

impl PredefinedCMap {
    const fn new(name: &'static str, size: usize, compressed: &'static [u8]) -> Self {
        PredefinedCMap {
            name,
            size,
            compressed,
            decoded: OnceLock::new(),
        }
    }

    fn decode(&self) -> Option<CMap> {
        let table =
            miniz_oxide::inflate::decompress_to_vec_with_limit(self.compressed, self.size).ok()?;
        let mut reader = TableReader(&table);
        // independent of the document that asks first
        let mut builder = CMapBuilder::new(&Budget::new(Limits::for_file_size(1 << 30)));
        let used = reader.string()?;
        if !used.is_empty() {
            builder.use_cmap(predefined_cmap(&used)?).ok()?;
        }
        builder.set_name(Some(self.name.to_owned()));
        builder.set_registry(Some(reader.string()?));
        builder.set_ordering(Some(reader.string()?));
        builder.set_supplement(reader.int()?);
        builder.set_w_mode(reader.int()?);
        for _ in 0..reader.length()? {
            let (begin, end) = (reader.bytes()?, reader.bytes()?);
            builder.add_code_space(begin, end).ok()?;
        }
        for (start, end, cid) in reader.cid_ranges(|_| None)? {
            builder.add_not_def_range(start, end, cid).ok()?;
        }
        let similar = reader.string()?;
        let ranges = if similar.is_empty() {
            reader.cid_ranges(|_| None)?
        } else {
            let similar = predefined_cmap(&similar)?;
            let conversion = CodeConversion::from_id(*reader.take(1)?.first()?)?;
            reader.cid_ranges(|code| Some(similar.cids.get(conversion.convert(code)?)?.0))?
        };
        for (start, end, cid) in ranges {
            builder.add_cid_range(start, end, cid).ok()?;
        }
        for (code, _, text) in reader.unicode_ranges()? {
            builder.add_unicode_char(code, unicode_text(&text)).ok()?;
        }
        for (start, end, text) in reader.unicode_ranges()? {
            builder
                .add_unicode_range(start.into(), end.into(), &text)
                .ok()?;
        }
        Some(builder.build())
    }
}

/// `loadCMap`: a predefined CMap by its name. An empty name selects the
/// resource directory in the original, which is parsed as an empty CMap.
pub fn predefined_cmap(name: &str) -> Option<&'static CMap> {
    static EMPTY: OnceLock<CMap> = OnceLock::new();
    if name.is_empty() {
        return Some(EMPTY.get_or_init(CMap::default));
    }
    let index = CMAPS.binary_search_by_key(&name, |cmap| cmap.name).ok()?;
    let cmap = CMAPS.get(index)?;
    cmap.decoded.get_or_init(|| cmap.decode()).as_ref()
}

pub fn predefined_cmap_names() -> impl Iterator<Item = &'static str> {
    CMAPS.iter().map(|cmap| cmap.name)
}

struct TableReader<'a>(&'a [u8]);

impl<'a> TableReader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (bytes, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(bytes)
    }

    fn unsigned(&mut self) -> Option<u64> {
        let mut number = 0;
        for shift in (0..u64::BITS).step_by(7) {
            let byte = *self.take(1)?.first()?;
            number |= u64::from(byte & 0x7F) << shift;
            if byte < 0x80 {
                return Some(number);
            }
        }
        None
    }

    fn length(&mut self) -> Option<usize> {
        self.unsigned()?.try_into().ok()
    }

    fn signed(&mut self) -> Option<i64> {
        let number = self.unsigned()?;
        Some((number >> 1) as i64 ^ -((number & 1) as i64))
    }

    fn int(&mut self) -> Option<i32> {
        self.signed()?.try_into().ok()
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let length = self.length()?;
        self.take(length)
    }

    fn string(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?.to_vec()).ok()
    }

    /// First and last code of each entry.
    fn codes(&mut self) -> Option<Vec<(i32, i32)>> {
        let count = self.length()?;
        let starts: Vec<i64> = (0..count).map(|_| self.signed()).collect::<Option<_>>()?;
        let mut expected = 0i64;
        starts
            .into_iter()
            .map(|difference| {
                let start = expected.checked_add(difference)?;
                let end = start.checked_add(self.signed()?)?;
                expected = end.checked_add(1)?;
                Some((start.try_into().ok()?, end.try_into().ok()?))
            })
            .collect()
    }

    /// `similar` is the expected value for the first code of an entry.
    fn values(
        &mut self,
        codes: &[(i32, i32)],
        similar: impl Fn(i32) -> Option<i32>,
    ) -> Option<Vec<u16>> {
        let low = self.take(codes.len())?;
        let high = self.take(codes.len())?;
        let mut following = 0u16;
        let differences = low.iter().zip(high);
        let values = codes.iter().zip(differences).map(|((start, end), bytes)| {
            let number = u16::from_le_bytes([*bytes.0, *bytes.1]);
            let difference = (number >> 1) ^ (number & 1).wrapping_neg();
            let expected = similar(*start).map_or(following, |value| value as u16);
            let value = expected.wrapping_add(difference);
            following = value.wrapping_add((end - start) as u16).wrapping_add(1);
            value
        });
        Some(values.collect())
    }

    fn cid_ranges(&mut self, similar: impl Fn(i32) -> Option<i32>) -> Option<Vec<(i32, i32, i32)>> {
        let codes = self.codes()?;
        let cids = self.values(&codes, similar)?;
        let ranges = codes.into_iter().zip(cids);
        Some(
            ranges
                .map(|((start, end), cid)| (start, end, cid.into()))
                .collect(),
        )
    }

    fn unicode_ranges(&mut self) -> Option<Vec<(i32, i32, Vec<u8>)>> {
        let codes = self.codes()?;
        let lengths: Vec<usize> = codes.iter().map(|_| self.length()).collect::<Option<_>>()?;
        let short: Vec<(i32, i32)> = codes
            .iter()
            .zip(&lengths)
            .filter(|(_, length)| **length == 2)
            .map(|(code, _)| *code)
            .collect();
        let mut short = self.values(&short, |_| None)?.into_iter();
        codes
            .into_iter()
            .zip(lengths)
            .map(|((start, end), length)| {
                let text = if length == 2 {
                    short.next()?.to_be_bytes().to_vec()
                } else {
                    self.take(length)?.to_vec()
                };
                Some((start, end, text))
            })
            .collect()
    }
}
