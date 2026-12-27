// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/as/filters/io/ASBufferedInFilter.java

use super::BUFFER_SIZE;
use crate::stream::ByteStream;
use crate::{Error, Result};

/// The encoded bytes a filter has fetched but not processed yet, as in the
/// subclasses of `ASBufferedInFilter`.
///
/// `end` is -1 after an attempt to read behind the end of the input, and
/// `begin` can overtake `end` if a filter pops from an empty buffer. Bytes
/// behind `end` keep their old values, which such a pop returns.
#[derive(Debug)]
pub struct FilterBuffer {
    bytes: Box<[u8]>,
    begin: i32,
    end: i32,
}

impl Default for FilterBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl FilterBuffer {
    pub fn new() -> Self {
        FilterBuffer {
            bytes: vec![0; BUFFER_SIZE].into(),
            begin: 0,
            end: 0,
        }
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// `bufferSize()`
    pub fn size(&self) -> i32 {
        self.end - self.begin
    }

    /// `feedBuffer(getBufferCapacity())`
    pub fn feed(&mut self, input: &mut dyn ByteStream) -> Result<Option<usize>> {
        let count = input.read(&mut self.bytes)?;
        self.begin = 0;
        self.end = count.map_or(-1, |count| count as i32);
        Ok(count)
    }

    /// `addToBuffer(BF_BUFFER_SIZE)`: fills the rest of the buffer.
    pub fn add(&mut self, input: &mut dyn ByteStream) -> Result<Option<usize>> {
        let end = usize::try_from(self.end).map_err(|_| out_of_bounds())?;
        let rest = self.bytes.get_mut(end..).ok_or_else(out_of_bounds)?;
        let mut added = vec![0; rest.len()];
        let count = input.read(&mut added)?;
        rest.copy_from_slice(&added);
        self.end = BUFFER_SIZE as i32;
        Ok(count)
    }

    /// `bufferPop()`
    pub fn pop(&mut self) -> Result<u8> {
        let byte = usize::try_from(self.begin)
            .ok()
            .and_then(|begin| self.bytes.get(begin))
            .ok_or_else(out_of_bounds)?;
        self.begin += 1;
        Ok(*byte)
    }

    /// `bufferPopArray(byte[], int)`: the next bytes, at most `count`. `None`
    /// is Java's -1, which also means one byte too many was popped.
    pub fn pop_array(&mut self, count: usize) -> Result<Option<&[u8]>> {
        let available = i32::try_from(count).unwrap_or(i32::MAX).min(self.size());
        if available == -1 {
            return Ok(None);
        }
        let range = usize::try_from(self.begin)
            .ok()
            .zip(usize::try_from(available).ok())
            .map(|(begin, available)| begin..begin + available)
            .ok_or_else(out_of_bounds)?;
        let bytes = self.bytes.get(range).ok_or_else(out_of_bounds)?;
        self.begin += available;
        Ok(Some(bytes))
    }

    /// The part of `reset()` that concerns the buffer.
    pub fn clear(&mut self) {
        self.bytes.fill(0);
        self.begin = 0;
        self.end = 0;
    }
}

pub(super) fn out_of_bounds() -> Error {
    Error::runtime("Array index out of bounds")
}
