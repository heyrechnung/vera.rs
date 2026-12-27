// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/pdfa/parsers/pkcs7/
//   DEREncodedInputStream.java, DEREncodedValue.java

use super::indefinite_length::{self, len_bytes};
use super::input_buffer::InputBuffer;
use super::{DerError, DerResult};

pub(super) const TAG_INTEGER: u8 = 0x02;
pub(super) const TAG_BIT_STRING: u8 = 0x03;
pub(super) const TAG_NULL: u8 = 0x05;
pub(super) const TAG_OBJECT_ID: u8 = 0x06;
pub(super) const TAG_UTC_TIME: u8 = 0x17;
pub(super) const TAG_GENERALIZED_TIME: u8 = 0x18;
pub(super) const TAG_SEQUENCE: u8 = 0x30;
pub(super) const TAG_SET: u8 = 0x31;

#[derive(Debug, Clone)]
pub(super) struct DerInputStream {
    buffer: InputBuffer,
}

impl DerInputStream {
    pub fn from_bytes(data: &[u8]) -> DerResult<Self> {
        if data.len() < 2 {
            return Err(DerError::Io);
        }
        let buffer = if data[1] == 0x80 {
            let converted = indefinite_length::convert(data, usize::MAX)?.ok_or(DerError::Io)?;
            InputBuffer::new(&converted)
        } else {
            InputBuffer::new(data)
        };
        Ok(DerInputStream { buffer })
    }

    fn from_buffer(mut buffer: InputBuffer) -> Self {
        buffer.set_mark();
        DerInputStream { buffer }
    }

    pub fn reset(&mut self) {
        self.buffer.reset();
    }

    pub fn available(&self) -> usize {
        self.buffer.available()
    }

    pub fn remaining(&self) -> &[u8] {
        self.buffer.remaining()
    }

    pub fn peek(&self) -> DerResult<u8> {
        self.buffer.peek()
    }

    /// `getDEREncodedValue()`
    pub fn value(&mut self) -> DerResult<DerValue> {
        DerValue::read(&mut self.buffer)
    }

    pub fn oid(&mut self) -> DerResult<Vec<u8>> {
        if self.buffer.read() != Some(TAG_OBJECT_ID) {
            return Err(DerError::Io);
        }
        let length = definite_length(&mut self.buffer)?;
        let oid = self.remaining().get(..length).ok_or(DerError::Io)?.to_vec();
        self.buffer.skip(length);
        if oid.last().is_none_or(|last| last & 0x80 != 0) {
            return Err(DerError::Io);
        }
        let mut starts_number = true;
        for byte in &oid {
            if starts_number && *byte == 0x80 {
                return Err(DerError::Io);
            }
            starts_number = byte & 0x80 == 0;
        }
        Ok(oid)
    }

    /// `getBigInteger()`
    pub fn skip_integer(&mut self) -> DerResult<()> {
        if self.buffer.read() != Some(TAG_INTEGER) {
            return Err(DerError::Io);
        }
        let length = definite_length(&mut self.buffer)?;
        self.buffer.big_integer(length)?;
        Ok(())
    }

    pub fn sequence(&mut self) -> DerResult<DerValues> {
        match self.buffer.read_or_ff() {
            TAG_SEQUENCE => self.read_values(TAG_SEQUENCE),
            _ => Err(DerError::Io),
        }
    }

    pub fn set(&mut self) -> DerResult<DerValues> {
        match self.buffer.read_or_ff() {
            TAG_SET => self.read_values(TAG_SET),
            _ => Err(DerError::Io),
        }
    }

    /// `getSet(len, true)`: any tag is accepted.
    pub fn implicit_set(&mut self) -> DerResult<DerValues> {
        let tag = self.buffer.read_or_ff();
        self.read_values(tag)
    }

    fn read_values(&mut self, tag: u8) -> DerResult<DerValues> {
        let length = match read_length(&mut self.buffer)? {
            Some(length) => length,
            None => {
                let input = self.buffer.remaining_with_previous(2);
                let converted = indefinite_length::convert(input, usize::MAX);
                // After an error the caller may go on behind the consumed data.
                self.buffer.skip(usize::MAX);
                self.buffer = InputBuffer::new(&converted?.ok_or(DerError::Io)?);
                skip_converted_tag(&mut self.buffer, tag)?;
                definite_length(&mut self.buffer)?
            }
        };
        let mut values = self.buffer.dup();
        values.truncate(length)?;
        if self.available() != length {
            self.buffer.skip(length);
            return DerValues::new(values);
        }
        // Java reads the values from the stream itself here, so an error leaves
        // the position at the broken value.
        let start = values.clone();
        let mut count = 0;
        while self.available() > 0 {
            DerValue::read(&mut self.buffer)?;
            count += 1;
        }
        Ok(DerValues {
            buffer: start,
            count,
        })
    }
}

/// Values of a sequence or set. They were all read once before this exists, so
/// reading them again does not fail.
pub(super) struct DerValues {
    buffer: InputBuffer,
    count: usize,
}

impl DerValues {
    fn new(buffer: InputBuffer) -> DerResult<Self> {
        let mut rest = buffer.clone();
        let mut count = 0;
        while rest.available() > 0 {
            DerValue::read(&mut rest)?;
            count += 1;
        }
        Ok(DerValues { buffer, count })
    }

    /// Number of values not yet returned.
    pub fn len(&self) -> usize {
        self.count
    }
}

impl Iterator for DerValues {
    type Item = DerResult<DerValue>;

    fn next(&mut self) -> Option<Self::Item> {
        self.count = self.count.checked_sub(1)?;
        Some(DerValue::read(&mut self.buffer))
    }
}

#[derive(Debug, Clone)]
pub(super) struct DerValue {
    pub tag: u8,
    pub length: usize,
    pub input: DerInputStream,
}

impl DerValue {
    fn read(buffer: &mut InputBuffer) -> DerResult<Self> {
        let tag = buffer.read_or_ff();
        if let Some(length) = read_length(buffer)? {
            let mut content = buffer.dup();
            content.truncate(length)?;
            buffer.skip(length);
            return Ok(DerValue {
                tag,
                length,
                input: DerInputStream::from_buffer(content),
            });
        }
        // Java copies everything behind the value as well. An empty bit string
        // looks at one byte of it, nothing else can tell the difference.
        let converted = indefinite_length::convert(buffer.remaining_with_previous(2), 1)?
            .ok_or(DerError::Io)?;
        let mut content = InputBuffer::new(&converted);
        skip_converted_tag(&mut content, tag)?;
        let length = definite_length(&mut content)?;
        content.truncate(length)?;
        // The converted length plus the end marker, not the original length: with
        // nested indefinite lengths the next value starts at the wrong place.
        buffer.skip(length.saturating_add(2));
        Ok(DerValue {
            tag,
            length,
            input: DerInputStream::from_buffer(content),
        })
    }

    /// `new DEREncodedInputStream(value.toByteArray())`
    pub fn reopen(&self) -> DerResult<DerInputStream> {
        DerInputStream::from_bytes(&encode(
            self.tag,
            self.input.buffer.marked_content(self.length),
        ))
    }

    /// `getBigInteger()`, big-endian bytes.
    pub fn big_integer(&mut self) -> DerResult<std::rc::Rc<[u8]>> {
        if self.tag != TAG_INTEGER {
            return Err(DerError::Io);
        }
        let length = self.input.available();
        self.input.buffer.big_integer(length)
    }

    /// Checks of `getBitString()`.
    pub fn check_bit_string(&self) -> DerResult<()> {
        if self.tag != TAG_BIT_STRING {
            return Err(DerError::Io);
        }
        self.input.buffer.check_bit_string()
    }

    pub fn is_constructed(&self) -> bool {
        self.tag & 0x20 != 0
    }

    pub fn is_context_specific(&self, number: u8) -> bool {
        self.tag & 0xC0 == 0x80 && self.tag & 0x1F == number
    }
}

pub(super) fn encode(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut bytes = vec![tag];
    bytes.extend_from_slice(&len_bytes(content.len()));
    bytes.extend_from_slice(content);
    bytes
}

/// Java compares a signed byte with an unsigned value here. An indefinite
/// length therefore fails for every context-specific tag.
fn skip_converted_tag(buffer: &mut InputBuffer, tag: u8) -> DerResult<()> {
    if buffer.read() != Some(tag) || tag >= 0x80 {
        return Err(DerError::Io);
    }
    Ok(())
}

fn definite_length(buffer: &mut InputBuffer) -> DerResult<usize> {
    read_length(buffer)?.ok_or(DerError::Io)
}

/// `getLength`: `None` for the indefinite form.
fn read_length(buffer: &mut InputBuffer) -> DerResult<Option<usize>> {
    let first = buffer.read().ok_or(DerError::Io)?;
    if first & 0x80 == 0 {
        return Ok(Some(first.into()));
    }
    let count = first & 0x7F;
    if count == 0 {
        return Ok(None);
    }
    if count > 4 {
        return Err(DerError::Io);
    }
    let mut length = i32::from(buffer.read_or_ff());
    if length == 0 {
        return Err(DerError::Io);
    }
    for _ in 1..count {
        length = (length << 8) | i32::from(buffer.read_or_ff());
    }
    if length <= 127 {
        return Err(DerError::Io);
    }
    usize::try_from(length).map(Some).map_err(|_| DerError::Io)
}
