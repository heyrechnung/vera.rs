// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: BaseCharStringParser.java, CFFNumber.java

//! Reads glyph widths from charstrings. The Type 1 parser is shared by CFF
//! and Type 1 programs.

pub(crate) mod type1;
pub(super) mod type2;

use vera_parser::Error;
use vera_parser::limits::Budget;

use crate::input::Parsed;

/// `CFFNumber`
#[derive(Debug, Clone, Copy)]
pub(crate) enum CffNumber {
    Integer(i32),
    Real(f32),
}

impl CffNumber {
    pub fn integer(self) -> i64 {
        match self {
            CffNumber::Integer(value) => value.into(),
            CffNumber::Real(value) => value as i64,
        }
    }

    pub fn real(self) -> f32 {
        match self {
            CffNumber::Integer(value) => value as f32,
            CffNumber::Real(value) => value,
        }
    }
}

/// Bytes followed by zeros. Java copies INDEX items with `Arrays.copyOfRange`,
/// which fills up items that end behind the data.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct PaddedBytes<'a> {
    pub bytes: &'a [u8],
    pub padding: usize,
}

impl PaddedBytes<'_> {
    pub fn len(&self) -> usize {
        self.bytes.len() + self.padding
    }

    pub fn get(&self, index: usize) -> Option<u8> {
        match self.bytes.get(index) {
            Some(byte) => Some(*byte),
            None => (index < self.len()).then_some(0),
        }
    }

    fn take_first(&mut self) -> Option<u8> {
        if let Some((first, rest)) = self.bytes.split_first() {
            self.bytes = rest;
            return Some(*first);
        }
        self.padding = self.padding.checked_sub(1)?;
        Some(0)
    }
}

/// The stack of byte streams and the operand stack.
struct CharStringReader<'a, 'b> {
    streams: Vec<PaddedBytes<'a>>,
    stack: Vec<CffNumber>,
    budget: &'b Budget,
}

impl<'a, 'b> CharStringReader<'a, 'b> {
    fn new(char_string: PaddedBytes<'a>, budget: &'b Budget) -> Self {
        CharStringReader {
            streams: vec![char_string],
            stack: Vec::new(),
            budget,
        }
    }

    /// Continues in the calling charstring at the end of a subroutine.
    fn next_byte(&mut self) -> Parsed<Option<u8>> {
        self.budget.steps(1)?;
        while let Some(stream) = self.streams.last_mut() {
            if let Some(byte) = stream.take_first() {
                return Ok(Some(byte));
            }
            self.streams.pop();
        }
        Ok(None)
    }

    /// Missing bytes of a number are 0.
    fn operand_byte(&mut self) -> Parsed<u8> {
        Ok(self.next_byte()?.unwrap_or(0))
    }

    fn operand_i16(&mut self) -> Parsed<i16> {
        Ok(i16::from_be_bytes([
            self.operand_byte()?,
            self.operand_byte()?,
        ]))
    }

    fn operand_i32(&mut self) -> Parsed<i32> {
        Ok(i32::from_be_bytes([
            self.operand_byte()?,
            self.operand_byte()?,
            self.operand_byte()?,
            self.operand_byte()?,
        ]))
    }

    /// Numbers that start with 32 to 254 are the same in both formats.
    fn short_number(&mut self, first: u8) -> Parsed<CffNumber> {
        let first = i32::from(first);
        Ok(CffNumber::Integer(match first {
            ..247 => first - 139,
            247..251 => ((first - 247) << 8) + i32::from(self.operand_byte()?) + 108,
            _ => -((first - 251) << 8) - i32::from(self.operand_byte()?) - 108,
        }))
    }

    fn push(&mut self, number: CffNumber) -> Parsed<()> {
        if self.stack.len() >= self.budget.limits().max_font_stack {
            return Err(Error::Limit("operands in a charstring").into());
        }
        self.stack.push(number);
        Ok(())
    }

    fn pop(&mut self, count: usize) {
        self.stack.truncate(self.stack.len().saturating_sub(count));
    }

    fn call(&mut self, subroutine: PaddedBytes<'a>) -> Parsed<()> {
        // a subroutine that calls itself never ends in Java
        if self.streams.len() >= self.budget.limits().max_font_stack {
            return Err(Error::Limit("nested charstring subroutines").into());
        }
        self.streams.push(subroutine);
        Ok(())
    }

    fn skip_padding(&mut self) {
        if let Some(stream) = self.streams.last_mut()
            && stream.bytes.is_empty()
        {
            stream.padding = 0;
        }
    }
}
