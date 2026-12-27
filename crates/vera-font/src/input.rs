// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: TrueTypeBaseParser.java,
// CFFFileBaseParser.java

use vera_parser::Error;
use vera_parser::source::{ByteSource, SeekableInput};
use vera_parser::stream::{ByteStream, ParserStream};

pub(crate) type Parsed<T> = Result<T, Fault>;

/// An error inside a parser. The original catches `IndexOutOfBoundsException`
/// in some places, other runtime errors never.
#[derive(Debug, Clone)]
pub(crate) enum Fault {
    Index,
    Error(Error),
}

impl Fault {
    pub fn io(message: impl Into<String>) -> Self {
        Fault::Error(Error::io(message))
    }

    pub fn runtime(message: impl Into<String>) -> Self {
        Fault::Error(Error::runtime(message))
    }

    /// `catch (IndexOutOfBoundsException e) { throw new IOException(...) }`
    pub fn index_to_io(self, message: &str) -> Self {
        match self {
            Fault::Index => Fault::io(message),
            error => error,
        }
    }

    /// True for `catch (IOException | ArrayIndexOutOfBoundsException e)`.
    pub fn is_io_or_index(&self) -> bool {
        match self {
            Fault::Index => true,
            Fault::Error(error) => error.is_io(),
        }
    }
}

impl From<Error> for Fault {
    fn from(error: Error) -> Self {
        Fault::Error(error)
    }
}

impl From<Fault> for Error {
    fn from(fault: Fault) -> Self {
        match fault {
            Fault::Index => Error::runtime("Index out of bounds"),
            Fault::Error(error) => error,
        }
    }
}

/// Reads big-endian numbers from a font file.
#[derive(Debug)]
pub(crate) struct FontInput {
    input: SeekableInput,
}

impl FontInput {
    pub fn new(source: ByteSource) -> Self {
        FontInput {
            input: SeekableInput::new(source),
        }
    }

    pub fn source(&self) -> &ByteSource {
        self.input.source()
    }

    pub fn offset(&self) -> i64 {
        self.input.offset()
    }

    /// Negative if the cursor of a memory stream is behind the end.
    pub fn remaining(&self) -> i64 {
        self.input.stream_length() - self.input.offset()
    }

    pub fn seek(&mut self, offset: i64) -> Parsed<()> {
        Ok(self.input.seek(offset)?)
    }

    pub fn skip(&mut self, count: usize) -> Parsed<()> {
        self.input.skip(count)?;
        Ok(())
    }

    /// `read(byte[], int)`: leaves the rest of the buffer as it is at the end
    /// of the stream.
    pub fn read(&mut self, buffer: &mut [u8]) -> Parsed<()> {
        self.input.read(buffer)?;
        Ok(())
    }

    /// `read()`
    pub fn read_byte(&mut self) -> Parsed<Option<u8>> {
        self.input.read_byte().map_err(read_fault)
    }

    /// `peek()`
    pub fn peek(&mut self) -> Parsed<Option<u8>> {
        self.input.peek().map_err(read_fault)
    }

    pub fn u8(&mut self) -> Parsed<u8> {
        self.read_byte()?
            .ok_or_else(|| Fault::io("End of file is reached"))
    }

    pub fn u16(&mut self) -> Parsed<u16> {
        Ok(u16::from_be_bytes([self.u8()?, self.u8()?]))
    }

    pub fn u32(&mut self) -> Parsed<u32> {
        Ok(u32::from(self.u16()?) << 16 | u32::from(self.u16()?))
    }
}

/// The only runtime error of a single-byte read is an array index behind the
/// buffer of a memory stream.
fn read_fault(error: Error) -> Fault {
    match error {
        Error::Runtime(_) => Fault::Index,
        error => Fault::Error(error),
    }
}
