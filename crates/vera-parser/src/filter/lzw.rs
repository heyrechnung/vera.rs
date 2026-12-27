// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/filters/COSFilterLZWDecode.java

use super::{InFilter, IntegerParam, OutputMeter};
use crate::stream::ByteStream;
use crate::{Error, Result};

const CLEAR_TABLE: u16 = 256;
const END_OF_DATA: u16 = 257;
const FIRST_FREE_CODE: usize = 258;
const MAX_TABLE_SIZE: usize = 4096;

/// A table entry: the bytes of `prefix`, followed by `last`.
#[derive(Clone, Copy)]
struct Sequence {
    prefix: u16,
    first: u8,
    last: u8,
}

pub(super) struct LzwDecode {
    input: Box<dyn ByteStream>,
    bits: BitReader,
    /// Entries for the codes from [`FIRST_FREE_CODE`] on.
    sequences: Vec<Sequence>,
    /// Decoded bytes, delivered up to `chunk_position`.
    chunk: Vec<u8>,
    chunk_position: usize,
    code_length: u8,
    early_change: usize,
    previous_code: Option<u16>,
    meter: OutputMeter,
}

impl LzwDecode {
    pub(super) fn new(
        input: Box<dyn ByteStream>,
        early_change: IntegerParam,
        meter: OutputMeter,
    ) -> Self {
        let early_change = match early_change {
            IntegerParam::Value(value) if value as i32 == 0 => 0,
            _ => 1,
        };
        LzwDecode {
            input,
            bits: BitReader::default(),
            sequences: Vec::new(),
            chunk: Vec::new(),
            chunk_position: 0,
            code_length: 9,
            early_change,
            previous_code: None,
            meter,
        }
    }

    fn table_size(&self) -> usize {
        FIRST_FREE_CODE + self.sequences.len()
    }

    /// Decodes the next code into `chunk`. False at the end of the data. That
    /// is no final state: the next call goes on with the bits behind it.
    fn next_chunk(&mut self) -> Result<bool> {
        loop {
            let Some(code) = self.bits.read_bits(&mut *self.input, self.code_length)? else {
                return Ok(false);
            };
            match code {
                CLEAR_TABLE => {
                    self.code_length = 9;
                    self.sequences.clear();
                    self.previous_code = None;
                }
                END_OF_DATA => return Ok(false),
                _ => {
                    self.decode_code(code)?;
                    self.code_length = self.next_code_length();
                    self.previous_code = Some(code);
                    return Ok(true);
                }
            }
        }
    }

    fn decode_code(&mut self, code: u16) -> Result<()> {
        if usize::from(code) < self.table_size() {
            if let Some(previous) = self.previous_code {
                let last = self.first_byte(code)?;
                self.add_sequence(previous, last)?;
            }
            return self.expand(code, None);
        }
        // any code behind the table stands for the entry added next
        let previous = self.previous_code.ok_or_else(damaged)?;
        let last = self.first_byte(previous)?;
        self.expand(previous, Some(last))?;
        self.add_sequence(previous, last)
    }

    fn sequence(&self, code: u16) -> Result<Sequence> {
        usize::from(code)
            .checked_sub(FIRST_FREE_CODE)
            .and_then(|index| self.sequences.get(index))
            .copied()
            .ok_or_else(damaged)
    }

    fn first_byte(&self, code: u16) -> Result<u8> {
        match u8::try_from(code) {
            Ok(byte) => Ok(byte),
            Err(_) => Ok(self.sequence(code)?.first),
        }
    }

    fn add_sequence(&mut self, prefix: u16, last: u8) -> Result<()> {
        if self.table_size() < MAX_TABLE_SIZE {
            let first = self.first_byte(prefix)?;
            self.sequences.push(Sequence {
                prefix,
                first,
                last,
            });
        }
        Ok(())
    }

    fn expand(&mut self, mut code: u16, last: Option<u8>) -> Result<()> {
        self.chunk.clear();
        self.chunk_position = 0;
        self.chunk.extend(last);
        loop {
            if let Ok(byte) = u8::try_from(code) {
                self.chunk.push(byte);
                break;
            }
            let sequence = self.sequence(code)?;
            self.chunk.push(sequence.last);
            code = sequence.prefix;
        }
        self.chunk.reverse();
        Ok(())
    }

    fn next_code_length(&self) -> u8 {
        match self.table_size() + self.early_change {
            2048.. => 12,
            1024.. => 11,
            512.. => 10,
            _ => 9,
        }
    }

    fn read_chunks(&mut self, output: &mut [u8]) -> Result<Option<usize>> {
        if output.is_empty() {
            return Ok(Some(0));
        }
        let mut filled = 0;
        loop {
            if self.chunk_position == self.chunk.len() && !self.next_chunk()? {
                return Ok((filled > 0).then_some(filled));
            }
            let free = &mut output[filled..];
            let decoded = &self.chunk[self.chunk_position..];
            let count = decoded.len().min(free.len());
            free[..count].copy_from_slice(&decoded[..count]);
            // Java decodes one more code when the output is exactly full. An
            // error in it discards the bytes of this call.
            let is_full = decoded.len() > free.len();
            self.chunk_position += count;
            filled += count;
            if is_full {
                return Ok(Some(filled));
            }
        }
    }
}

impl InFilter for LzwDecode {
    fn decode(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        let count = self.read_chunks(buffer)?;
        self.meter.add(count.unwrap_or(0))?;
        Ok(count)
    }

    fn restart(&mut self) -> Result<()> {
        self.input.reset()?;
        self.bits = BitReader::default();
        self.code_length = 9;
        self.chunk.clear();
        self.chunk_position = 0;
        self.previous_code = None;
        self.sequences.clear();
        self.meter.restart();
        Ok(())
    }
}

fn damaged() -> Error {
    Error::io("Error in decoding LZW")
}

/// `ImageInputStreamImpl.readBits` on a `MemoryCacheImageInputStream`.
#[derive(Default)]
struct BitReader {
    /// The byte read last, if some of its bits are still to be read.
    current: Option<u8>,
    bit_offset: u8,
}

impl BitReader {
    /// At the end of the input, incomplete codes are dropped.
    fn read_bits(&mut self, input: &mut dyn ByteStream, count: u8) -> Result<Option<u16>> {
        let mut missing = i32::from(count) + i32::from(self.bit_offset);
        let bit_offset = (self.bit_offset + count) % 8;
        let mut value = 0u32;
        let mut byte = 0;
        while missing > 0 {
            self.bit_offset = 0;
            byte = match self.current.take() {
                Some(byte) => byte,
                None => {
                    let mut next = [0];
                    if input.read_array(&mut next)?.is_none() {
                        return Ok(None);
                    }
                    next[0]
                }
            };
            value = value << 8 | u32::from(byte);
            missing -= 8;
        }
        if bit_offset != 0 {
            self.current = Some(byte);
        }
        self.bit_offset = bit_offset;
        Ok(Some((value >> -missing & ((1 << count) - 1)) as u16))
    }
}
