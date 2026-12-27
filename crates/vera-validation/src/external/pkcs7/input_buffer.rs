// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/pdfa/parsers/pkcs7/InputBuffer.java

use std::rc::Rc;

use super::super::check_array_length;
use super::{DerError, DerResult, fatal};

/// `ByteArrayInputStream` over shared bytes. `data` may continue behind `count`,
/// and some reads look there.
#[derive(Debug, Clone)]
pub(super) struct InputBuffer {
    data: Rc<[u8]>,
    pos: usize,
    count: usize,
    mark: usize,
}

impl InputBuffer {
    pub fn new(data: &[u8]) -> Self {
        InputBuffer {
            data: data.into(),
            pos: 0,
            count: data.len(),
            mark: 0,
        }
    }

    pub fn dup(&self) -> Self {
        InputBuffer {
            mark: self.pos,
            ..self.clone()
        }
    }

    pub fn set_mark(&mut self) {
        self.mark = self.pos;
    }

    pub fn reset(&mut self) {
        self.pos = self.mark;
    }

    pub fn available(&self) -> usize {
        self.count - self.pos
    }

    pub fn truncate(&mut self, length: usize) -> DerResult<()> {
        if length > self.available() {
            return Err(DerError::Io);
        }
        self.count = self.pos + length;
        Ok(())
    }

    pub fn skip(&mut self, length: usize) {
        self.pos += length.min(self.available());
    }

    pub fn peek(&self) -> DerResult<u8> {
        self.remaining().first().copied().ok_or(DerError::Io)
    }

    pub fn read(&mut self) -> Option<u8> {
        let byte = self.remaining().first().copied()?;
        self.pos += 1;
        Some(byte)
    }

    /// `(byte) read()`: the end of the data reads as 0xFF.
    pub fn read_or_ff(&mut self) -> u8 {
        self.read().unwrap_or(0xFF)
    }

    pub fn remaining(&self) -> &[u8] {
        &self.data[self.pos..self.count]
    }

    /// The remaining bytes and `count` bytes before them.
    pub fn remaining_with_previous(&self, count: usize) -> &[u8] {
        &self.data[self.pos.saturating_sub(count)..self.count]
    }

    pub fn marked_content(&self, length: usize) -> &[u8] {
        let content = &self.data[self.mark..self.count];
        &content[..length.min(content.len())]
    }

    /// `getBigInteger(int)`, big-endian bytes. Only the end of the array stops
    /// it, not the end of the value.
    pub fn big_integer(&mut self, length: usize) -> DerResult<Rc<[u8]>> {
        check_array_length(i32::try_from(length).unwrap_or(i32::MAX)).map_err(DerError::Fatal)?;
        let bytes = self
            .data
            .get(self.pos..self.pos.saturating_add(length))
            .ok_or(DerError::ArrayIndex)?;
        if bytes.is_empty() {
            return Err(fatal("NumberFormatException: Zero length BigInteger"));
        }
        let bytes = bytes.into();
        self.skip(length);
        Ok(bytes)
    }

    /// Checks of `getBitString()`.
    pub fn check_bit_string(&self) -> DerResult<()> {
        let padding = *self.data.get(self.pos).ok_or(DerError::ArrayIndex)?;
        if padding > 7 {
            return Err(DerError::Io);
        }
        match self.available() {
            0 => Err(fatal("NegativeArraySizeException: -1")),
            1 if padding != 0 => Err(DerError::ArrayIndex),
            _ => Ok(()),
        }
    }
}
