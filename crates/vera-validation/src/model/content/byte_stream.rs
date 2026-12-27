// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use vera_parser::Result;
use vera_parser::stream::ByteStream;

/// Counts the bytes that are read from a stream.
pub(super) struct CountingStream {
    stream: Box<dyn ByteStream>,
    count: Arc<AtomicU64>,
}

impl CountingStream {
    pub fn new(stream: Box<dyn ByteStream>, count: &Arc<AtomicU64>) -> Self {
        CountingStream {
            stream,
            count: Arc::clone(count),
        }
    }

    fn count(&self, bytes: Option<usize>) {
        let bytes = bytes.unwrap_or(0) as u64;
        self.count.fetch_add(bytes, Ordering::Relaxed);
    }
}

impl ByteStream for CountingStream {
    fn read_byte(&mut self) -> Result<Option<u8>> {
        let byte = self.stream.read_byte()?;
        self.count(byte.map(|_| 1));
        Ok(byte)
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        let read = self.stream.read(buffer)?;
        self.count(read);
        Ok(read)
    }

    fn read_array(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        let read = self.stream.read_array(buffer)?;
        self.count(read);
        Ok(read)
    }

    fn read_buffer(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        let read = self.stream.read_buffer(buffer)?;
        self.count(read);
        Ok(read)
    }

    fn skip(&mut self, size: usize) -> Result<usize> {
        let skipped = self.stream.skip(size)?;
        self.count(Some(skipped));
        Ok(skipped)
    }

    fn reset(&mut self) -> Result<()> {
        self.stream.reset()
    }
}

pub(super) struct EmptyStream;

impl ByteStream for EmptyStream {
    fn read_byte(&mut self) -> Result<Option<u8>> {
        Ok(None)
    }

    fn read(&mut self, _buffer: &mut [u8]) -> Result<Option<usize>> {
        Ok(None)
    }

    fn skip(&mut self, _size: usize) -> Result<usize> {
        Ok(0)
    }

    fn reset(&mut self) -> Result<()> {
        Ok(())
    }
}
