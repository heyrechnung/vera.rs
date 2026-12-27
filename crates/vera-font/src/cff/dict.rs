// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CFFFontBaseParser.java,
// CFFFileBaseParser.java, CFFType1FontProgram.java, CFFCIDFontProgram.java

use vera_parser::source::ByteSource;

use super::charstring::{CffNumber, PaddedBytes};
use super::index::CffIndex;
use super::widths::subr_bias;
use crate::input::{Fault, FontInput, Parsed};
use crate::tables::CFF_STANDARD_STRINGS;

/// No operator looks at more operands than `FontMatrix`.
const OPERANDS_IN_USE: usize = 6;
const OPERANDS_KEPT: usize = 512;

/// Top DICT operators that not every reader evaluates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DictKind {
    /// Only looks for the `ROS` operator.
    RosCheck,
    Type1,
    Cid,
}

/// Reads Top DICTs, Font DICTs and Private DICTs. A value stays until another
/// DICT replaces it.
#[derive(Debug)]
pub(super) struct DictParser<'a> {
    pub input: FontInput,
    strings: &'a CffIndex,
    kind: DictKind,
    stack: Vec<CffNumber>,

    pub contains_ros: bool,
    pub char_set_offset: i64,
    pub encoding_offset: i64,
    pub char_strings_offset: i64,
    pub char_string_type: i32,
    pub font_matrix: Option<[f32; 6]>,
    pub fd_array_offset: i64,
    pub fd_select_offset: i64,
    private_dict_offset: i64,
    private_dict_size: i64,

    pub default_width: i32,
    pub nominal_width: i32,
    subrs_offset: Option<i64>,
}

impl<'a> DictParser<'a> {
    pub fn new(source: ByteSource, strings: &'a CffIndex, kind: DictKind) -> Self {
        DictParser {
            input: FontInput::new(source),
            strings,
            kind,
            stack: Vec::new(),
            contains_ros: false,
            char_set_offset: 0,
            encoding_offset: 0,
            char_strings_offset: 0,
            char_string_type: 2,
            font_matrix: None,
            fd_array_offset: 0,
            fd_select_offset: 0,
            private_dict_offset: 0,
            private_dict_size: 0,
            default_width: 0,
            nominal_width: 0,
            subrs_offset: None,
        }
    }

    pub fn read_top_dict(&mut self, start: i64, end: i64) -> Parsed<()> {
        self.stack.clear();
        self.input.seek(start)?;
        while self.input.offset() < end {
            self.read_top_dict_entry()
                .map_err(|fault| fault.index_to_io("Error in processing Top DICT in CFF file"))?;
        }
        self.stack.clear();
        Ok(())
    }

    /// Reads the Private DICT that the last `Private` operator names.
    pub fn read_private_dict(&mut self) -> Parsed<()> {
        let end = self
            .private_dict_offset
            .wrapping_add(self.private_dict_size);
        self.input.seek(self.private_dict_offset)?;
        while self.input.offset() < end {
            self.read_private_dict_entry()?;
        }
        Ok(())
    }

    /// `readLocalSubrsAndBias`: the bias is 0 without local subroutines.
    pub fn read_local_subrs(&mut self) -> Parsed<(Option<CffIndex>, i32)> {
        let Some(offset) = self.subrs_offset else {
            return Ok((None, 0));
        };
        self.input.seek(offset)?;
        let subrs = CffIndex::read(&mut self.input)?;
        let bias = match self.char_string_type {
            1 => 0,
            _ => subr_bias(subrs.len()),
        };
        Ok((Some(subrs), bias))
    }

    fn read_top_dict_entry(&mut self) -> Parsed<()> {
        let Some(operator) = self.read_operator()? else {
            return Ok(());
        };
        match operator {
            // weight, only its string is checked
            4 => {
                let sid = self.operand(1)?.integer() as i32;
                string_by_sid(self.strings, sid)?;
            }
            15 => self.char_set_offset = self.operand(1)?.integer(),
            16 if self.kind == DictKind::Type1 => {
                self.encoding_offset = self.operand(1)?.integer();
            }
            17 => self.char_strings_offset = self.operand(1)?.integer(),
            18 => {
                self.private_dict_size = self.operand(2)?.integer();
                self.private_dict_offset = self.operand(1)?.integer();
            }
            12 => match self.input.u8()? {
                6 => self.char_string_type = self.operand(1)?.integer() as i32,
                7 => {
                    let mut matrix = [0.0; 6];
                    for (value, position) in matrix.iter_mut().zip((1..=6).rev()) {
                        *value = self.operand(position)?.real();
                    }
                    self.font_matrix = Some(matrix);
                }
                30 => self.contains_ros = true,
                36 if self.kind == DictKind::Cid => {
                    self.fd_array_offset = self.operand(1)?.integer();
                }
                37 if self.kind == DictKind::Cid => {
                    self.fd_select_offset = self.operand(1)?.integer();
                }
                _ => {}
            },
            _ => {}
        }
        self.stack.clear();
        Ok(())
    }

    /// Two-byte operators are not known here, their second byte is read as
    /// the next entry.
    fn read_private_dict_entry(&mut self) -> Parsed<()> {
        let Some(operator) = self.read_operator()? else {
            return Ok(());
        };
        if !(19..=21).contains(&operator) {
            self.stack.clear();
            return Ok(());
        }
        if let Some(value) = self.stack.pop() {
            self.stack.clear();
            match operator {
                19 => {
                    let offset = value.integer().wrapping_add(self.private_dict_offset);
                    // Java uses -1 for "no subroutines"
                    self.subrs_offset = (offset != -1).then_some(offset);
                }
                20 => self.default_width = value.integer() as i32,
                _ => self.nominal_width = value.integer() as i32,
            }
        }
        Ok(())
    }

    /// Pushes a number, skips a reserved byte or returns an operator.
    fn read_operator(&mut self) -> Parsed<Option<u8>> {
        // Font DICTs can overlap, the file does not bound their total size
        self.input.source().budget().steps(1)?;
        match self.input.peek()? {
            Some(28..=30 | 32..=254) => {
                let number = self.read_number()?;
                if self.stack.len() == OPERANDS_KEPT {
                    self.stack.drain(..OPERANDS_KEPT - OPERANDS_IN_USE);
                }
                self.stack.push(number);
                Ok(None)
            }
            _ => Ok(Some(self.input.u8()?).filter(|operator| *operator < 22)),
        }
    }

    /// Counts from the top of the stack, starting with 1.
    fn operand(&self, position: usize) -> Parsed<CffNumber> {
        self.stack
            .len()
            .checked_sub(position)
            .and_then(|index| self.stack.get(index).copied())
            .ok_or(Fault::Index)
    }

    fn read_number(&mut self) -> Parsed<CffNumber> {
        let first = self.input.u8()?;
        Ok(CffNumber::Integer(match first {
            30 => return self.read_real(),
            // unsigned, although the specification says signed
            28 => self.input.u16()?.into(),
            29 => self.input.u32()? as i32,
            ..247 => i32::from(first) - 139,
            247..251 => ((i32::from(first) - 247) << 8) + i32::from(self.input.u8()?) + 108,
            _ => -((i32::from(first) - 251) << 8) - i32::from(self.input.u8()?) - 108,
        }))
    }

    fn read_real(&mut self) -> Parsed<CffNumber> {
        let mut text = String::new();
        'number: loop {
            let byte = self.input.u8()?;
            for nibble in [byte >> 4, byte & 0x0F] {
                match nibble {
                    0..=9 => text.push(char::from(b'0' + nibble)),
                    0xA => text.push('.'),
                    0xB => text.push('E'),
                    0xC => text.push_str("E-"),
                    0xE => text.push('-'),
                    _ => break 'number,
                }
            }
        }
        text.parse()
            .map(CffNumber::Real)
            .map_err(|_| Fault::io("Invalid number format"))
    }
}

/// `getStringBySID`
pub(super) fn string_by_sid(strings: &CffIndex, sid: i32) -> Parsed<PaddedBytes<'_>> {
    const MESSAGE: &str = "Can't get string with given SID";
    let index = usize::try_from(sid).map_err(|_| Fault::io(MESSAGE))?;
    match CFF_STANDARD_STRINGS.get(index) {
        Some(name) => Ok(PaddedBytes {
            bytes: name.as_bytes(),
            padding: 0,
        }),
        None => strings
            .get(sid - CFF_STANDARD_STRINGS.len() as i32)
            .map_err(|fault| fault.index_to_io(MESSAGE)),
    }
}
