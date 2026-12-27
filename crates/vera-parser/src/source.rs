// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/io/SeekableInputStream.java,
// io/InternalInputStream.java, as/io/ASMemoryInStream.java

use std::sync::Arc;

use crate::limits::{Budget, Memory};
use crate::stream::{ByteStream, ParserStream};
use crate::{Error, Limits, Result};

/// `SeekableInputStream.MAX_BUFFER_SIZE`: shorter streams stay in memory.
const MEMORY_THRESHOLD: usize = 10240;

/// veraPDF reads files and small in-memory streams through different classes
/// that fail differently on invalid offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    /// `InternalInputStream`: a seek past the end is a runtime error.
    File,
    /// `ASMemoryInStream`: a seek past the end is an I/O error.
    Memory,
}

/// Immutable bytes, or a part of them. Cloning is cheap; every reader has its
/// own cursor.
#[derive(Debug, Clone)]
pub struct ByteSource {
    data: Arc<[u8]>,
    /// Negative if a file stream was cut before the start of the file. Reading
    /// there is an I/O error.
    start: i64,
    /// Lies before `start` if a memory stream was cut with a negative length.
    end: i64,
    kind: SourceKind,
    /// Of a decoded stream, released with the last copy.
    memory: Arc<Memory>,
}

impl ByteSource {
    /// A source with a budget of its own.
    pub fn new(data: Arc<[u8]>, kind: SourceKind) -> Self {
        let budget = Budget::new(Limits::for_file_size(data.len()));
        Self::with_budget(data, kind, &budget)
    }

    pub fn with_budget(data: Arc<[u8]>, kind: SourceKind, budget: &Arc<Budget>) -> Self {
        Self::with_memory(data, kind, Memory::new(budget))
    }

    fn with_memory(data: Arc<[u8]>, kind: SourceKind, memory: Memory) -> Self {
        let end = data.len() as i64;
        ByteSource {
            data,
            start: 0,
            end,
            kind,
            memory: Arc::new(memory),
        }
    }

    /// The same bytes with another budget.
    pub(crate) fn charged_to(self, budget: &Arc<Budget>) -> Self {
        ByteSource {
            memory: Arc::new(Memory::new(budget)),
            ..self
        }
    }

    /// The budget of the document that the bytes belong to.
    pub fn budget(&self) -> &Arc<Budget> {
        self.memory.budget()
    }

    /// `SeekableInputStream.getSeekableStream(InputStream)` for a stream that
    /// is not seekable itself. For a [`SeekableInput`] use
    /// [`SeekableInput::take_remaining`].
    pub fn from_stream(stream: &mut dyn ByteStream, budget: &Arc<Budget>) -> Result<Self> {
        let memory = Memory::new(budget);
        let mut data = Vec::new();
        let mut chunk = [0; 2048];
        while data.len() < MEMORY_THRESHOLD {
            match stream.read_buffer(&mut chunk)? {
                Some(count) => append(&mut data, &chunk[..count], &memory)?,
                None => return Ok(Self::with_memory(data.into(), SourceKind::Memory, memory)),
            }
        }
        while let Some(count) = stream.read_array(&mut chunk)? {
            append(&mut data, &chunk[..count], &memory)?;
        }
        Ok(Self::with_memory(data.into(), SourceKind::File, memory))
    }

    /// `new ASMemoryInStream(InputStream)`
    pub fn memory_from_stream(stream: &mut dyn ByteStream, budget: &Arc<Budget>) -> Result<Self> {
        let memory = Memory::new(budget);
        let mut data = Vec::new();
        let mut chunk = [0; 8192];
        while let Some(count) = stream.read_buffer(&mut chunk)? {
            append(&mut data, &chunk[..count], &memory)?;
        }
        Ok(Self::with_memory(data.into(), SourceKind::Memory, memory))
    }

    pub fn as_slice(&self) -> &[u8] {
        usize::try_from(self.start)
            .ok()
            .zip(usize::try_from(self.end).ok())
            .and_then(|(start, end)| self.data.get(start..end))
            .unwrap_or(&[])
    }

    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn kind(&self) -> SourceKind {
        self.kind
    }

    /// `getStream(long startOffset, long length)`
    pub fn stream(&self, start_offset: i64, length: i64) -> Result<Self> {
        match self.kind {
            SourceKind::File => self.file_range(start_offset, length),
            // offset 0 is rejected as well
            SourceKind::Memory
                if start_offset > 0
                    && start_offset < self.end
                    && start_offset.wrapping_add(length) <= self.end =>
            {
                self.memory_range(start_offset, length)
            }
            SourceKind::Memory => Err(Error::io("Invalid range of memory stream")),
        }
    }

    /// `getSeekableStream(long startOffset, long length)`
    pub fn seekable_stream(&self, start_offset: i64, length: i64) -> Result<Self> {
        match self.kind {
            SourceKind::File => self.file_range(start_offset, length),
            SourceKind::Memory => self.memory_range(start_offset, length),
        }
    }

    /// The length is cut at the end of the file, not at the end of `self`, and
    /// a negative one selects everything up to there.
    fn file_range(&self, start_offset: i64, length: i64) -> Result<Self> {
        let start = self.start.wrapping_add(start_offset);
        let left = (self.data.len() as i64).wrapping_sub(start);
        if left < 0 {
            return Err(Error::io("Offset is greater than full stream size"));
        }
        let size = if length < 0 { left } else { length.min(left) };
        Ok(ByteSource {
            start,
            end: start + size,
            ..self.clone()
        })
    }

    fn memory_range(&self, start_offset: i64, length: i64) -> Result<Self> {
        let start = (start_offset as i32).wrapping_add(self.start as i32);
        if start < 0 {
            return Err(Error::runtime("Range precedes start of buffer"));
        }
        let end = i64::from(start.wrapping_add(length as i32));
        if end > self.end {
            return Err(Error::runtime("Range exceeds end of buffer"));
        }
        Ok(ByteSource {
            start: start.into(),
            end,
            ..self.clone()
        })
    }
}

/// Growing the vector and the final copy need the bytes twice.
fn append(data: &mut Vec<u8>, bytes: &[u8], memory: &Memory) -> Result<()> {
    memory.add(2 * bytes.len())?;
    data.extend_from_slice(bytes);
    Ok(())
}

/// `SeekableInputStream`: a cursor over a [`ByteSource`].
#[derive(Debug, Clone)]
pub struct SeekableInput {
    source: ByteSource,
    offset: i64,
    reset_offset: i64,
}

impl SeekableInput {
    pub fn new(source: ByteSource) -> Self {
        SeekableInput {
            source,
            offset: 0,
            reset_offset: 0,
        }
    }

    pub fn source(&self) -> &ByteSource {
        &self.source
    }

    pub fn offset(&self) -> i64 {
        self.offset
    }

    /// `getCurrentOffset()`: the offset in the outermost source.
    pub fn current_offset(&self) -> i64 {
        self.source.start.wrapping_add(self.offset)
    }

    pub fn stream_length(&self) -> i64 {
        self.source.end - self.source.start
    }

    pub fn seek(&mut self, offset: i64) -> Result<()> {
        if offset < 0 {
            return Err(Error::io(format!("Can't seek for offset {offset}")));
        }
        match self.source.kind {
            SourceKind::File if offset > self.stream_length() => {
                return Err(Error::runtime(
                    "Destination offset is greater than stream length",
                ));
            }
            // compares with the end in the outermost source, so a cursor of a
            // part can leave that part
            SourceKind::Memory if offset > self.source.end => {
                return Err(Error::io(format!("Can't seek for offset {offset}")));
            }
            _ => {}
        }
        self.offset = offset;
        Ok(())
    }

    pub fn seek_from_current_position(&mut self, distance: i64) -> Result<()> {
        self.seek(self.offset.wrapping_add(distance))
    }

    pub fn seek_from_end(&mut self, distance: i64) -> Result<()> {
        self.seek(self.stream_length().wrapping_sub(distance))
    }

    /// `mark(int)`: `reset` goes to the current offset from now on.
    pub fn mark(&mut self) {
        self.reset_offset = self.offset;
    }

    /// `SeekableInputStream.getSeekableStream(InputStream)` for a seekable
    /// stream: the bytes from the cursor on. The cursor moves to the end.
    pub fn take_remaining(&mut self) -> Result<ByteSource> {
        let remaining = self.stream_length() - self.offset;
        let source = self.source.seekable_stream(self.offset, remaining)?;
        self.seek_from_end(0)?;
        Ok(source)
    }

    fn read_error(&self) -> Error {
        match self.source.kind {
            SourceKind::File => Error::io("Negative seek offset"),
            SourceKind::Memory => Error::runtime("Read outside of the buffer"),
        }
    }

    fn byte_at_cursor(&self) -> Result<Option<u8>> {
        let position = self.current_offset();
        let at_end = match self.source.kind {
            SourceKind::File => position >= self.source.end,
            SourceKind::Memory => position == self.source.end,
        };
        if at_end {
            return Ok(None);
        }
        usize::try_from(position)
            .ok()
            .and_then(|position| self.source.data.get(position))
            .map(|byte| Some(*byte))
            .ok_or_else(|| self.read_error())
    }
}

impl ByteStream for SeekableInput {
    fn read_byte(&mut self) -> Result<Option<u8>> {
        let byte = self.byte_at_cursor()?;
        if byte.is_some() {
            self.offset += 1;
        }
        Ok(byte)
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        if self.source.kind == SourceKind::File && buffer.is_empty() {
            return Ok(Some(0));
        }
        let position = self.current_offset();
        if position == self.source.end {
            return Ok(None);
        }
        let count = (self.source.end - position).min(buffer.len() as i64);
        let bytes = usize::try_from(position)
            .ok()
            .zip(usize::try_from(count).ok())
            .and_then(|(position, count)| self.source.data.get(position..position + count))
            .ok_or_else(|| Error::io("Can't write bytes into passed buffer: too small."))?;
        buffer[..bytes.len()].copy_from_slice(bytes);
        self.offset += count;
        Ok(Some(bytes.len()))
    }

    /// Java returns a negative number if the cursor of a memory stream is
    /// behind the end; the cursor moves back to the end then.
    fn skip(&mut self, size: usize) -> Result<usize> {
        let distance = (self.stream_length() - self.offset).min(size as i64);
        self.offset += distance;
        Ok(usize::try_from(distance).unwrap_or(0))
    }

    fn reset(&mut self) -> Result<()> {
        self.offset = self.reset_offset;
        Ok(())
    }
}

impl ParserStream for SeekableInput {
    fn next_byte(&mut self) -> Result<u8> {
        self.read_byte()?
            .ok_or_else(|| Error::io("End of file is reached"))
    }

    fn peek(&mut self) -> Result<Option<u8>> {
        self.byte_at_cursor()
    }

    fn unread(&mut self, count: usize) -> Result<()> {
        self.seek(self.offset - count as i64)
    }

    fn is_eof(&self) -> bool {
        self.offset == self.stream_length()
    }
}
