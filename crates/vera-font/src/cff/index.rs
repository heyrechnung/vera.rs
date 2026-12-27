// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CFFIndex.java, CFFFileBaseParser.java

use std::ops::Range;

use vera_parser::source::ByteSource;

use super::charstring::PaddedBytes;
use crate::input::{Fault, FontInput, Parsed};

const MAX_DATA_SIZE: i64 = 100_000_000;

/// An INDEX structure. Items are read from the font file when needed.
#[derive(Debug, Clone)]
pub(super) struct CffIndex {
    source: ByteSource,
    count: usize,
    offset_size: usize,
    offsets_start: usize,
    data: Range<usize>,
}

impl CffIndex {
    /// Reads the INDEX at the cursor and moves the cursor behind it.
    pub fn read(input: &mut FontInput) -> Parsed<Self> {
        let count = usize::from(input.u16()?);
        let mut index = CffIndex {
            source: input.source().clone(),
            count,
            offset_size: 0,
            offsets_start: 0,
            data: 0..0,
        };
        if count == 0 {
            return Ok(index);
        }
        index.offset_size = usize::from(input.u8()?);
        if !(1..=4).contains(&index.offset_size) {
            return Err(Fault::io("Bad offset size"));
        }
        let offsets_size = index.offset_size * (count + 1);
        if input.remaining() < offsets_size as i64 {
            // the kind of the error depends on where the bytes end
            for _ in 0..offsets_size {
                input.u8()?;
            }
            return Err(Fault::io("Index data size exceeds remaining stream length"));
        }
        index.offsets_start = position(input)?;
        input.skip(offsets_size)?;
        let end = index.offset(count);
        if end < 1 {
            return Err(Fault::io("Wrong index data offset"));
        }
        let data_size = i64::from(end) - 1;
        if data_size > MAX_DATA_SIZE || data_size > input.remaining() {
            return Err(Fault::io("Index data size exceeds maximum allowed size"));
        }
        let data_start = position(input)?;
        index.data = data_start..data_start + data_size as usize;
        input.skip(index.data.len())?;
        Ok(index)
    }

    pub fn source(&self) -> &ByteSource {
        &self.source
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn data_len(&self) -> usize {
        self.data.len()
    }

    /// `getOffset(i)`, 0 if there is no such offset.
    pub fn offset(&self, item: usize) -> i32 {
        let start = self.offsets_start + item * self.offset_size;
        self.source
            .as_slice()
            .get(start..start + self.offset_size)
            .unwrap_or_default()
            .iter()
            .fold(0, |offset, byte| offset << 8 | i32::from(*byte))
    }

    /// The distance from the start of the INDEX to the first item, plus the
    /// offset of that item.
    pub fn position(&self, item: usize) -> i64 {
        let offsets_size = self.offset_size * (self.count + 1);
        i64::from(self.offset(item)) - 1 + 3 + offsets_size as i64
    }

    pub fn get(&self, item: i32) -> Parsed<PaddedBytes<'_>> {
        let item = usize::try_from(item).map_err(|_| Fault::Index)?;
        if item >= self.count {
            return Err(Fault::Index);
        }
        let (start, end) = (self.offset(item), self.offset(item + 1));
        if start <= 0 || end <= 0 {
            return Err(Fault::Index);
        }
        let size = usize::try_from(end - start)
            .map_err(|_| Fault::runtime("Index item ends before its start"))?;
        let bytes = self
            .source
            .as_slice()
            .get(self.data.clone())
            .and_then(|data| data.get(start as usize - 1..))
            .ok_or(Fault::Index)?;
        Ok(pad(bytes, size))
    }
}

/// The first `size` bytes, filled up with zeros.
pub(super) fn pad(bytes: &[u8], size: usize) -> PaddedBytes<'_> {
    let bytes = bytes.get(..size).unwrap_or(bytes);
    PaddedBytes {
        bytes,
        padding: size - bytes.len(),
    }
}

fn position(input: &FontInput) -> Parsed<usize> {
    usize::try_from(input.offset()).map_err(|_| Fault::Index)
}
