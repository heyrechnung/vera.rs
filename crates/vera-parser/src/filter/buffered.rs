// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/as/filters/io/ASBufferedInFilter.java

use std::sync::Arc;

use super::buffer::out_of_bounds;
use super::{BUFFER_SIZE, InFilter};
use crate::source::{ByteSource, SourceKind};
use crate::stream::{ByteStream, ParserStream};
use crate::{Error, Result};

const SIZE: i32 = BUFFER_SIZE as i32;
const HALF: i32 = SIZE / 2;
const FEED_THRESHOLD: i32 = 3 * SIZE / 4;
const TOKEN_STREAM_SIZE: usize = 10240;

/// `ASBufferedInFilter` in its other role: a look-ahead buffer over decoded
/// bytes that allows to peek and unread on a stream that cannot seek.
pub struct BufferedStream {
    input: Box<dyn ByteStream>,
    bytes: Box<[u8]>,
    pos: i32,
    /// End of the data in `bytes`, -1 as long as it is not reached.
    eod: i32,
    /// Result of the last read from `input`.
    last_fed: i32,
    read_counter: i32,
}

impl BufferedStream {
    pub fn new(input: Box<dyn ByteStream>) -> Result<Self> {
        let mut stream = BufferedStream {
            input,
            bytes: vec![0; BUFFER_SIZE].into(),
            pos: 0,
            eod: -1,
            last_fed: 0,
            read_counter: 0,
        };
        stream.initialize()?;
        Ok(stream)
    }

    fn initialize(&mut self) -> Result<()> {
        self.fill_from(HALF)?;
        self.pos = HALF;
        Ok(())
    }

    /// `peek(int)`
    pub fn peek_at(&self, distance: i32) -> Result<Option<u8>> {
        let index = self.pos.wrapping_add(distance);
        if !(0..=SIZE).contains(&index) {
            return Err(Error::io(format!("Can't peek at index {index}")));
        }
        if self.eod != -1 && index >= self.eod {
            return Ok(None);
        }
        self.bytes
            .get(index as usize)
            .map(|byte| Some(*byte))
            .ok_or_else(out_of_bounds)
    }

    pub fn reset_read_counter(&mut self) {
        self.read_counter = 0;
    }

    pub fn read_counter(&self) -> i32 {
        self.read_counter
    }

    /// `getStreamUntilToken(byte[])`: the bytes up to and including `token`.
    /// As in Java, the source is padded with zeros to the size of the buffer
    /// used, and the byte behind the token is lost.
    pub fn stream_until_token(&mut self, token: &[u8]) -> Result<ByteSource> {
        let mut data = vec![0; token.len()];
        let count = self.decode(&mut data)?;
        let mut byte = self.next_byte()?;
        if count != Some(token.len()) {
            return Err(Error::io("Stream is shorter than finishing token"));
        }
        while !self.is_eof() && !data.ends_with(token) {
            data.push(byte);
            byte = self.next_byte()?;
        }
        let mut capacity = TOKEN_STREAM_SIZE;
        while data.len() >= capacity {
            capacity *= 2;
        }
        data.resize(capacity, 0);
        Ok(ByteSource::new(Arc::from(data), SourceKind::Memory))
    }

    /// `readFromStreamToBuffer(int offset, int len)`: fills `bytes` from
    /// `offset` on. A short read counts as the end of the stream.
    fn fill_from(&mut self, offset: i32) -> Result<()> {
        let free = usize::try_from(offset)
            .ok()
            .and_then(|offset| self.bytes.get_mut(offset..))
            .ok_or_else(out_of_bounds)?;
        let count = self.input.read_array(free)?;
        self.last_fed = count.map_or(-1, |count| count as i32);
        if count != Some(free.len()) {
            self.eod = offset + self.last_fed.max(0);
        }
        Ok(())
    }

    fn feed(&mut self) -> Result<()> {
        if self.pos > HALF {
            let count = self.pos - HALF;
            self.shift(count);
            self.fill_from(SIZE - count)?;
        }
        Ok(())
    }

    fn shift(&mut self, count: i32) {
        let count = count.clamp(0, SIZE);
        self.bytes.copy_within(count as usize.., 0);
        self.pos -= count;
        if self.eod != -1 {
            self.eod -= count;
        }
    }

    /// `copyFromBuffer`
    fn copy_to(&self, buffer: &mut [u8]) -> Result<usize> {
        let end = if self.eod == -1 {
            SIZE
        } else {
            self.eod.min(SIZE)
        };
        let count = (end - self.pos).min(i32::try_from(buffer.len()).unwrap_or(i32::MAX));
        let source = usize::try_from(self.pos)
            .ok()
            .zip(usize::try_from(count).ok())
            .and_then(|(pos, count)| self.bytes.get(pos..pos + count))
            .ok_or_else(out_of_bounds)?;
        buffer[..source.len()].copy_from_slice(source);
        Ok(source.len())
    }
}

impl InFilter for BufferedStream {
    fn decode(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        if self.is_eof() {
            return Ok(None);
        }
        if (buffer.len() as i64) < i64::from(self.last_fed) {
            let count = self.copy_to(buffer)?;
            self.pos += count as i32;
            if self.pos > FEED_THRESHOLD {
                self.feed()?;
            }
            self.read_counter = self.read_counter.wrapping_add(count as i32);
            return Ok(Some(count));
        }
        let copied = self.copy_to(buffer)?;
        let read = self.input.read_array(&mut buffer[copied..])?.unwrap_or(0);
        let count = copied + read;
        self.shift(i32::try_from(count).unwrap_or(i32::MAX));
        // Java copies the read bytes into its buffer and fails if there are more
        let target = BUFFER_SIZE.checked_sub(count).ok_or_else(out_of_bounds)?;
        self.bytes[target..].copy_from_slice(&buffer[..count]);
        self.pos = SIZE;
        self.feed()?;
        self.read_counter = self.read_counter.wrapping_add(count as i32);
        Ok(Some(count))
    }

    fn restart(&mut self) -> Result<()> {
        self.input.reset()?;
        self.bytes.fill(0);
        self.last_fed = 0;
        self.pos = 0;
        self.read_counter = 0;
        self.eod = -1;
        self.initialize()
    }
}

impl ParserStream for BufferedStream {
    fn next_byte(&mut self) -> Result<u8> {
        if self.is_eof() {
            return Ok(0xFF);
        }
        let byte = usize::try_from(self.pos)
            .ok()
            .and_then(|pos| self.bytes.get(pos).copied())
            .ok_or_else(out_of_bounds)?;
        self.pos += 1;
        if self.pos > FEED_THRESHOLD && self.eod == -1 {
            self.feed()?;
        }
        self.read_counter = self.read_counter.wrapping_add(1);
        Ok(byte)
    }

    fn peek(&mut self) -> Result<Option<u8>> {
        self.peek_at(0)
    }

    fn unread(&mut self, count: usize) -> Result<()> {
        let index = i64::from(self.pos) - count as i64;
        if index < 0 {
            return Err(Error::io(format!("Can't unread for index {index}")));
        }
        self.pos = index as i32;
        self.read_counter = self.read_counter.wrapping_sub(count as i32);
        Ok(())
    }

    fn is_eof(&self) -> bool {
        self.eod != -1 && self.pos >= self.eod
    }
}
