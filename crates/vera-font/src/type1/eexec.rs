// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: EexecFilterDecode.java

use vera_parser::filter::{BUFFER_SIZE, InFilter};
use vera_parser::source::{ByteSource, SeekableInput, SourceKind};
use vera_parser::stream::{ByteStream, ParserStream};
use vera_parser::{Error, Result};

const C1: u32 = 52845;
const C2: u32 = 22719;
const EEXEC_KEY: u32 = 55665;
const CHAR_STRING_KEY: u32 = 4330;

/// Decrypts the private part of a Type 1 program or one of its charstrings.
pub(super) struct EexecDecode {
    input: SeekableInput,
    bytes_to_discard: i32,
    key: u32,
}

impl EexecDecode {
    pub fn new(source: ByteSource) -> Self {
        EexecDecode {
            input: SeekableInput::new(source),
            bytes_to_discard: 4,
            key: EEXEC_KEY,
        }
    }

    /// `len_iv` is the number of random bytes at the start.
    pub fn for_char_string(source: ByteSource, len_iv: i32) -> Self {
        EexecDecode {
            input: SeekableInput::new(source),
            bytes_to_discard: len_iv,
            key: CHAR_STRING_KEY,
        }
    }
}

impl InFilter for EexecDecode {
    fn decode(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        let size = i32::try_from(buffer.len()).unwrap_or(i32::MAX);
        let wanted = self.bytes_to_discard.wrapping_add(size);
        let Ok(wanted) = usize::try_from(wanted) else {
            // a negative `lenIV`
            return if self.input.source().kind() == SourceKind::File || self.input.is_eof() {
                Ok(None)
            } else {
                Err(Error::io("Can't write bytes into passed buffer"))
            };
        };
        let mut encoded = [0; BUFFER_SIZE];
        let encoded = &mut encoded[..wanted.min(BUFFER_SIZE)];
        let Some(count) = self.input.read(encoded)? else {
            return Ok(None);
        };
        let result = (count as i32).wrapping_sub(self.bytes_to_discard);
        let Ok(result) = usize::try_from(result) else {
            return Ok(None);
        };
        if size == 0 {
            return Ok(Some(0));
        }
        if count == 0 {
            return Ok(None);
        }
        for (index, byte) in (0..).zip(&encoded[..count]) {
            let byte = u32::from(*byte);
            let decoded = byte ^ (self.key >> 8);
            if index >= self.bytes_to_discard {
                *usize::try_from(index - self.bytes_to_discard)
                    .ok()
                    .and_then(|index| buffer.get_mut(index))
                    .ok_or_else(|| Error::runtime("Index out of bounds"))? = decoded as u8;
            }
            self.key = (byte + self.key).wrapping_mul(C1).wrapping_add(C2) & 0xFFFF;
        }
        self.bytes_to_discard = (self.bytes_to_discard.wrapping_sub(count as i32)).max(0);
        Ok(Some(result))
    }

    fn restart(&mut self) -> Result<()> {
        Err(Error::io("An eexec stream cannot be read twice"))
    }
}
