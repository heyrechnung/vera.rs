// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/as/filters/io/COSFilterASCIIReader.java,
// cos/filters/COSFilterASCIIHexDecode.java, cos/filters/COSFilterASCII85Decode.java

use super::{BUFFER_SIZE, InFilter, OutputMeter};
use crate::stream::ByteStream;
use crate::{Error, Result};

/// The bytes of an ASCII filter without white space.
struct AsciiReader {
    input: Box<dyn ByteStream>,
    buffer: Box<[u8]>,
    position: usize,
    end_marker: u8,
    /// Survives `reset()`: a decoder that reached its end stays there.
    is_eod: bool,
}

impl AsciiReader {
    fn new(input: Box<dyn ByteStream>, end_marker: u8) -> Self {
        AsciiReader {
            input,
            buffer: vec![0; BUFFER_SIZE].into(),
            position: BUFFER_SIZE,
            end_marker,
            is_eod: false,
        }
    }

    /// The next byte, or `None` at the end marker. 0xFF counts as the end of
    /// the input.
    fn next(&mut self) -> Result<Option<u8>> {
        loop {
            if self.position == self.buffer.len() {
                // After a short read the rest of the buffer still holds bytes of
                // the previous block, and Java decodes them again.
                if self.input.read(&mut self.buffer)?.is_none() {
                    break;
                }
                self.position = 0;
            }
            let byte = self.buffer[self.position];
            self.position += 1;
            match byte {
                0 | 9 | 10 | 12 | 13 | 32 => {}
                0xFF => break,
                _ if byte == self.end_marker => break,
                _ => return Ok(Some(byte)),
            }
        }
        self.is_eod = true;
        Ok(None)
    }
}

/// `COSFilterASCIIHexDecode.decodeLoHex`: the value of a hex digit, 17 for
/// white space and 127 for everything else.
pub fn decode_lo_hex(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'A'..=b'F' => byte - b'A' + 10,
        b'a'..=b'f' => byte - b'a' + 10,
        0 | 9 | 10 | 12 | 13 | 32 => 17,
        _ => 127,
    }
}

pub struct AsciiHexDecode {
    reader: AsciiReader,
    meter: OutputMeter,
}

impl AsciiHexDecode {
    pub fn new(input: Box<dyn ByteStream>, meter: OutputMeter) -> Self {
        AsciiHexDecode {
            reader: AsciiReader::new(input, b'>'),
            meter,
        }
    }

    fn next_digit(&mut self) -> Result<Option<u8>> {
        match self.reader.next()? {
            Some(byte) if !byte.is_ascii_hexdigit() => {
                Err(Error::io("Can not read ASCII Hex string."))
            }
            digit => Ok(digit),
        }
    }

    fn next_decoded(&mut self) -> Result<Option<u8>> {
        if self.reader.is_eod {
            return Ok(None);
        }
        let Some(high) = self.next_digit()? else {
            return Ok(None);
        };
        // Java puts a NUL in place of a missing digit, which its table maps to
        // 17: "7>" is 0x81
        let low = self.next_digit()?.unwrap_or(0);
        Ok(Some(
            (decode_lo_hex(high) << 4).wrapping_add(decode_lo_hex(low)),
        ))
    }
}

impl InFilter for AsciiHexDecode {
    fn decode(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        if buffer.is_empty() {
            return Ok(Some(0));
        }
        let mut count = 0;
        while count < buffer.len() {
            let Some(byte) = self.next_decoded()? else {
                break;
            };
            buffer[count] = byte;
            count += 1;
        }
        self.meter.add(count)?;
        Ok((count > 0).then_some(count))
    }

    fn restart(&mut self) -> Result<()> {
        self.meter.restart();
        self.reader.input.reset()
    }
}

pub struct Ascii85Decode {
    reader: AsciiReader,
    /// Number of zero digits the next group starts with, because a `z` stood
    /// inside the previous group.
    zero_digits: usize,
    /// Decoded bytes that did not fit into the last buffer.
    surplus: Vec<u8>,
    meter: OutputMeter,
}

impl Ascii85Decode {
    pub fn new(input: Box<dyn ByteStream>, meter: OutputMeter) -> Self {
        Ascii85Decode {
            reader: AsciiReader::new(input, b'~'),
            zero_digits: 0,
            surplus: Vec::new(),
            meter,
        }
    }

    /// The next group of up to five digits, padded with `u`, and its length.
    fn next_group(&mut self) -> Result<Option<([u8; 5], usize)>> {
        if self.reader.is_eod {
            return Ok(None);
        }
        let start = self.zero_digits;
        let mut group = [b'!'; 5];
        for index in start..5 {
            match self.reader.next()? {
                None if index == 0 => return Ok(None),
                None => {
                    group[index..].fill(b'u');
                    return Ok(Some((group, index)));
                }
                // fills up this group, the next one starts with the same number
                // of zeros
                Some(b'z') => {
                    self.zero_digits = index;
                    return Ok(Some((group, 5)));
                }
                Some(digit @ b'!'..=b'u') => group[index] = digit,
                Some(_) => return Err(Error::io("Can not read ASCII85 string.")),
            }
        }
        self.zero_digits = 0;
        Ok(Some((group, 5)))
    }
}

impl InFilter for Ascii85Decode {
    fn decode(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        if buffer.is_empty() {
            return Ok(Some(0));
        }
        let mut filled = self.surplus.len().min(buffer.len());
        for (target, byte) in buffer.iter_mut().zip(self.surplus.drain(..filled)) {
            *target = byte;
        }
        while filled < buffer.len() {
            let Some((group, length)) = self.next_group()? else {
                break;
            };
            let value = group
                .iter()
                .fold(0u64, |value, digit| value * 85 + u64::from(digit - b'!'));
            let decoded = &(value as u32).to_be_bytes()[..length - 1];
            let count = decoded.len().min(buffer.len() - filled);
            buffer[filled..filled + count].copy_from_slice(&decoded[..count]);
            self.surplus.extend_from_slice(&decoded[count..]);
            filled += count;
        }
        self.meter.add(filled)?;
        Ok((filled > 0).then_some(filled))
    }

    fn restart(&mut self) -> Result<()> {
        self.meter.restart();
        self.reader.input.reset()
    }
}
