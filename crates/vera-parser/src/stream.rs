// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/as/io/ASInputStream.java,
// as/io/ASInputStreamWrapper.java, as/io/ASConcatenatedInputStream.java,
// as/filters/ASInFilter.java, parser/BaseParserInputStream.java

use crate::Result;

const CR: u8 = 13;

/// `ASInputStream`. Callers tell `Some(0)` ("nothing right now") from `None`
/// (end of stream), so `std::io::Read` does not fit.
///
/// Java has four `read` methods that differ in what they do at the end of a
/// stream and after errors. Callers must pick the one the original uses.
pub trait ByteStream: Send {
    /// `read()`
    fn read_byte(&mut self) -> Result<Option<u8>>;

    /// `read(byte[] buffer, int size)`
    fn read(&mut self, buffer: &mut [u8]) -> Result<Option<usize>>;

    /// `InputStream.read(byte[], int, int)`: loops over `read()` and hides an
    /// `IOException` that occurs after the first byte.
    fn read_array(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        read_bytewise(buffer, |rest| Ok(store_byte(self.read_byte()?, rest)))
    }

    /// `read(byte[] buffer)`: filters treat it like [`read`](Self::read), all
    /// other streams like [`read_array`](Self::read_array).
    fn read_buffer(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        self.read_array(buffer)
    }

    /// `skip(int size)`
    fn skip(&mut self, size: usize) -> Result<usize>;

    /// `reset()`: back to the start of the stream.
    fn reset(&mut self) -> Result<()>;
}

/// `BaseParserInputStream`: what a tokenizer needs from its source.
pub trait ParserStream: ByteStream {
    /// `readByte()`. At the end a seekable source fails, a buffered one
    /// returns 0xFF.
    fn next_byte(&mut self) -> Result<u8>;

    fn peek(&mut self) -> Result<Option<u8>>;

    fn unread(&mut self, count: usize) -> Result<()>;

    fn is_eof(&self) -> bool;
}

/// Fills `buffer` with `next`, which gets the free part and returns how many
/// bytes it has written, at least one.
pub(crate) fn read_bytewise(
    buffer: &mut [u8],
    mut next: impl FnMut(&mut [u8]) -> Result<Option<usize>>,
) -> Result<Option<usize>> {
    let mut count = 0;
    while count < buffer.len() {
        match next(&mut buffer[count..]) {
            Ok(Some(added)) => count += added,
            Ok(None) if count == 0 => return Ok(None),
            Ok(None) => break,
            Err(error) if count > 0 && error.is_io() => break,
            Err(error) => return Err(error),
        }
    }
    Ok(Some(count))
}

pub(crate) fn store_byte(byte: Option<u8>, buffer: &mut [u8]) -> Option<usize> {
    buffer[0] = byte?;
    Some(1)
}

/// `ASInputStreamWrapper`: `read_buffer` ends up in `read_array`, even if the
/// wrapped stream is a filter.
pub struct StreamWrapper {
    stream: Box<dyn ByteStream>,
}

impl StreamWrapper {
    pub fn new(stream: Box<dyn ByteStream>) -> Self {
        StreamWrapper { stream }
    }
}

impl ByteStream for StreamWrapper {
    fn read_byte(&mut self) -> Result<Option<u8>> {
        self.stream.read_byte()
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        self.stream.read(buffer)
    }

    fn read_array(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        self.stream.read_array(buffer)
    }

    fn skip(&mut self, size: usize) -> Result<usize> {
        self.stream.skip(size)
    }

    fn reset(&mut self) -> Result<()> {
        self.stream.reset()
    }
}

/// Stands in for a stream that cannot be decoded: an unknown filter, or an
/// `IOException` in `COSStream.getData`. `read` and `read_buffer` deliver the
/// raw bytes, `read_byte` and `read_array` report the end of the stream.
pub struct UndecodedStream {
    stream: Box<dyn ByteStream>,
}

impl UndecodedStream {
    pub fn new(stream: Box<dyn ByteStream>) -> Self {
        UndecodedStream { stream }
    }
}

impl ByteStream for UndecodedStream {
    fn read_byte(&mut self) -> Result<Option<u8>> {
        Ok(None)
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        self.stream.read(buffer)
    }

    fn read_buffer(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        self.read(buffer)
    }

    fn skip(&mut self, size: usize) -> Result<usize> {
        self.stream.skip(size)
    }

    fn reset(&mut self) -> Result<()> {
        self.stream.reset()
    }
}

/// `ASConcatenatedInputStream`: inserts a CR between two streams.
pub struct ConcatenatedStream {
    streams: Vec<Box<dyn ByteStream>>,
    index: usize,
}

impl ConcatenatedStream {
    pub fn new(streams: Vec<Box<dyn ByteStream>>) -> Self {
        ConcatenatedStream { streams, index: 0 }
    }

    /// Moves on to the next stream. False if there is none.
    fn advance(&mut self) -> bool {
        self.index += 1;
        self.index < self.streams.len()
    }
}

impl ByteStream for ConcatenatedStream {
    fn read_byte(&mut self) -> Result<Option<u8>> {
        let Some(stream) = self.streams.get_mut(self.index) else {
            return Ok(None);
        };
        if let Some(byte) = stream.read_byte()? {
            return Ok(Some(byte));
        }
        Ok(self.advance().then_some(CR))
    }

    /// A short read of one part drops the rest of that part.
    fn read(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        if self.index == self.streams.len() {
            return Ok(None);
        }
        let mut filled = 0;
        while filled < buffer.len() {
            let Some(stream) = self.streams.get_mut(self.index) else {
                break;
            };
            filled += stream.read(&mut buffer[filled..])?.unwrap_or(0);
            if filled < buffer.len() && self.advance() {
                buffer[filled] = CR;
                filled += 1;
            }
        }
        Ok(Some(filled))
    }

    fn skip(&mut self, size: usize) -> Result<usize> {
        let mut skipped = 0;
        while skipped < size {
            let Some(stream) = self.streams.get_mut(self.index) else {
                break;
            };
            skipped += stream.skip(size - skipped)?;
            if skipped < size && self.advance() {
                skipped += 1;
            }
        }
        Ok(skipped)
    }

    fn reset(&mut self) -> Result<()> {
        for stream in &mut self.streams {
            stream.reset()?;
        }
        self.index = 0;
        Ok(())
    }
}
