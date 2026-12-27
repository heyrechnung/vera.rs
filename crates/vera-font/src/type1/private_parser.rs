// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: Type1PrivateParser.java

use std::collections::HashMap;
use std::sync::Arc;

use vera_parser::cos::char_table::{is_space, is_token_delimiter};
use vera_parser::limits::Memory;
use vera_parser::parser::{BaseParser, TokenType};
use vera_parser::source::{ByteSource, SeekableInput};
use vera_parser::stream::{ByteStream, ParserStream};
use vera_parser::{Error, Result};

use super::eexec::EexecDecode;
use crate::cff::charstring::{CffNumber, PaddedBytes, type1};

pub(super) const DEFAULT_FONT_MATRIX: [f64; 6] = [0.001, 0.0, 0.0, 0.001, 0.0, 0.0];

/// The type and value of the current token. Names are read without the
/// tokenizer, which decodes `#XX` in them.
struct Token {
    token_type: TokenType,
    value: Vec<u8>,
}

/// Estimated bytes of the width of a glyph or subroutine.
const GLYPH_BYTES: usize = 120;

/// Reads the widths of the glyphs from the decrypted part of the program.
pub(super) struct Type1PrivateParser {
    base: BaseParser<SeekableInput>,
    token: Token,
    font_matrix: [f64; 6],
    len_iv: i32,
    glyph_widths: Option<HashMap<String, i32>>,
    char_strings_found: bool,
    subr_widths: Option<HashMap<i32, CffNumber>>,
    memory: Arc<Memory>,
}

impl Type1PrivateParser {
    pub fn new(source: ByteSource, font_matrix: [f64; 6], memory: &Arc<Memory>) -> Self {
        Type1PrivateParser {
            base: BaseParser::new(SeekableInput::new(source)),
            token: Token {
                token_type: TokenType::None,
                value: Vec::new(),
            },
            font_matrix,
            len_iv: 4,
            glyph_widths: None,
            char_strings_found: false,
            subr_widths: None,
            memory: Arc::clone(memory),
        }
    }

    /// `parse()` and `getGlyphWidths()`: `None` without `CharStrings`.
    pub fn parse(mut self) -> Result<Option<HashMap<String, i32>>> {
        self.base.skip_spaces(true)?;
        while self.token.token_type != TokenType::Eof
            && !(self.char_strings_found && self.token.value.starts_with(b"closefile"))
        {
            self.next_token()?;
            if self.token.token_type == TokenType::Name {
                match self.token.value.as_slice() {
                    b"CharStrings" => self.read_char_strings()?,
                    b"lenIV" => {
                        self.next_token()?;
                        if self.token.token_type == TokenType::Integer {
                            self.len_iv = self.integer() as i32;
                        }
                    }
                    b"Subrs" => self.read_subrs()?,
                    _ => {}
                }
            }
        }
        Ok(self.glyph_widths)
    }

    fn source(&mut self) -> &mut SeekableInput {
        self.base.source_mut()
    }

    /// The last integer that was read, also behind another token.
    fn integer(&self) -> i64 {
        self.base.token().integer
    }

    fn next_token(&mut self) -> Result<()> {
        self.base.skip_spaces(true)?;
        if self.source().peek()? != Some(b'/') {
            self.base.next_token()?;
            let token = self.base.token();
            self.token.token_type = token.token_type;
            if has_value(token.token_type) {
                self.token.value.clear();
                self.token.value.extend_from_slice(token.bytes());
            }
            return Ok(());
        }
        self.token.token_type = TokenType::Name;
        self.token.value.clear();
        self.source().next_byte()?;
        while !self.source().is_eof() {
            let byte = self.source().next_byte()?;
            if is_token_delimiter(byte) {
                self.source().unread(1)?;
                break;
            }
            self.token.value.push(byte);
        }
        Ok(())
    }

    fn read_char_strings(&mut self) -> Result<()> {
        self.char_strings_found = true;
        self.next_token()?;
        if self.token.token_type != TokenType::Integer {
            return Ok(());
        }
        let count = self.integer() as i32;
        // dict dup begin
        for _ in 0..3 {
            self.next_token()?;
        }
        for _ in 0..count {
            if !self.read_char_string()? {
                break;
            }
        }
        Ok(())
    }

    /// False at the end of a dictionary with fewer entries than announced.
    fn read_char_string(&mut self) -> Result<bool> {
        self.glyph_widths.get_or_insert_default();
        self.next_token()?;
        if self.token.token_type == TokenType::Keyword && self.token.value == b"end" {
            return Ok(false);
        }
        self.check_token_type(TokenType::Name)?;
        let glyph_name: String = self.token.value.iter().copied().map(char::from).collect();
        self.next_token()?;
        self.check_token_type(TokenType::Integer)?;
        let length = self.integer();
        self.skip_rd()?;
        self.skip_single_space()?;
        let start = self.source().offset();
        self.skip_char_string(length as i32)?;
        if let Some(width) = self.char_string_width(start, length)? {
            let width =
                if self.font_matrix.map(f64::to_bits) == DEFAULT_FONT_MATRIX.map(f64::to_bits) {
                    width.integer() as i32
                } else {
                    (f64::from(width.real()) * (self.font_matrix[0] * 1000.0)) as i32
                };
            self.memory.add(GLYPH_BYTES + glyph_name.len())?;
            self.glyph_widths
                .get_or_insert_default()
                .insert(glyph_name, width);
        }
        self.next_token()?;
        Ok(true)
    }

    /// A negative length goes back.
    fn skip_char_string(&mut self, length: i32) -> Result<()> {
        match usize::try_from(length) {
            Ok(length) => self.source().skip(length).map(|_| ()),
            Err(_) => self.source().seek_from_current_position(length.into()),
        }
    }

    fn read_subrs(&mut self) -> Result<()> {
        self.next_token()?;
        self.subr_widths.get_or_insert_default();
        let count = self.integer() as i32;
        // array
        self.next_token()?;
        for _ in 0..count {
            self.next_token()?;
            if self.token.value != b"dup" {
                break;
            }
            self.next_token()?;
            let number = self.integer() as i32;
            self.next_token()?;
            let length = self.integer();
            self.skip_rd()?;
            self.base.skip_spaces(false)?;
            let start = self.source().offset();
            // unlike `skip(int)` this ignores a negative length
            self.source().skip(usize::try_from(length).unwrap_or(0))?;
            if let Some(width) = self.char_string_width(start, length)? {
                self.memory.add(GLYPH_BYTES)?;
                self.subr_widths
                    .get_or_insert_default()
                    .insert(number, width);
            }
            // NP or "noaccess put"
            self.next_token()?;
            if self.token.value == b"noaccess" {
                self.next_token()?;
            }
        }
        Ok(())
    }

    fn char_string_width(&mut self, start: i64, length: i64) -> Result<Option<CffNumber>> {
        let encoded = self.source().source().stream(start, length)?;
        self.memory.budget().steps(encoded.len() as u64)?;
        let mut decode = EexecDecode::for_char_string(encoded, self.len_iv);
        let decoded = ByteSource::memory_from_stream(&mut decode, self.memory.budget())?;
        let char_string = PaddedBytes {
            bytes: decoded.as_slice(),
            padding: 0,
        };
        let subr_widths = self.subr_widths.as_ref();
        Ok(type1::char_string_width(
            char_string,
            subr_widths,
            self.memory.budget(),
        )?)
    }

    fn check_token_type(&self, expected: TokenType) -> Result<()> {
        if self.token.token_type != expected {
            return Err(Error::io(
                "Error in parsing Private dictionary of font 1 file",
            ));
        }
        Ok(())
    }

    /// Skips `RD` or `-|`.
    fn skip_rd(&mut self) -> Result<()> {
        self.base.skip_spaces(false)?;
        if self.source().read_byte()? == Some(b'-') {
            self.source().read_byte()?;
            Ok(())
        } else {
            self.source().unread(1)?;
            self.next_token()
        }
    }

    fn skip_single_space(&mut self) -> Result<()> {
        if !self.source().is_eof() && !is_space(self.source().next_byte()?) {
            self.source().unread(1)?;
        }
        Ok(())
    }
}

/// True if reading a token of this type replaces the value.
fn has_value(token_type: TokenType) -> bool {
    matches!(
        token_type,
        TokenType::Keyword
            | TokenType::Integer
            | TokenType::Real
            | TokenType::LitString
            | TokenType::HexString
    )
}
