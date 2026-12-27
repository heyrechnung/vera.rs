// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/parser/BaseParser.java,
// SeekableBaseParser.java, NotSeekableBaseParser.java,
// org/verapdf/pd/font/cmap/CMapBaseParser.java

use std::sync::Arc;

use super::token::{Keyword, Token, TokenType};
use crate::cos::char_table::{is_space, is_token_delimiter};
use crate::filter::{Ascii85Decode, BufferedStream, OutputMeter, decode_lo_hex};
use crate::limits::Budget;
use crate::source::{ByteSource, SeekableInput, SourceKind};
use crate::stream::{ByteStream, ParserStream};
use crate::{Error, Result};

const MAX_STRING_LENGTH: usize = 65535;
/// `COSFilterASCIIHexDecode.ER`
const NOT_HEX: u8 = 127;
/// `ASBufferedInFilter.START_BUFFER_SIZE`
const ASCII85_BUFFER_SIZE: usize = 10240;

pub fn is_digit(byte: u8) -> bool {
    byte.is_ascii_digit()
}

pub fn is_eol(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r')
}

/// Where the seekable and the buffered tokenizer differ.
pub trait TokenSource: ParserStream + Sized {
    /// Reads the string behind `<~` into the token.
    fn read_ascii85(parser: &mut BaseParser<Self>) -> Result<()>;

    /// `getErrorMessage(String)`
    fn error_message(&self, message: &str) -> String;

    /// Position to measure how far a token reaches. Constant if the source
    /// cannot go back.
    fn position(&self) -> i64;
}

/// `BaseParser`: splits a source into tokens.
pub struct BaseParser<S> {
    pub(super) source: S,
    pub(super) token: Token,
    is_ps_parser: bool,
    /// `CMapBaseParser.isEndOfComment`: a form feed ends a comment like CR.
    form_feed_ends_comment: bool,
    budget: Option<Arc<Budget>>,
}

impl<S: TokenSource> BaseParser<S> {
    pub fn new(source: S) -> Self {
        BaseParser {
            source,
            token: Token::default(),
            is_ps_parser: false,
            form_feed_ends_comment: false,
            budget: None,
        }
    }

    /// A tokenizer for PostScript: procedures, radix numbers, no `#` in names.
    pub fn new_postscript(source: S) -> Self {
        BaseParser {
            is_ps_parser: true,
            ..Self::new(source)
        }
    }

    pub(super) fn set_budget(&mut self, budget: Arc<Budget>) {
        self.budget = Some(budget);
    }

    pub fn token(&self) -> &Token {
        &self.token
    }

    pub fn source(&self) -> &S {
        &self.source
    }

    pub fn source_mut(&mut self) -> &mut S {
        &mut self.source
    }

    pub(super) fn error(&self, message: &str) -> Error {
        Error::Io(self.source.error_message(message))
    }

    pub(super) fn consume_budget(&self, bytes: i64) -> Result<()> {
        match &self.budget {
            Some(budget) => budget.read(bytes.unsigned_abs()),
            None => Ok(()),
        }
    }

    fn append(&mut self, byte: u8, append: bool) {
        if append {
            self.token.value.push(byte);
        }
    }

    /// `readUntilDelimiter()`: the word up to the next delimiter is the token
    /// value afterwards.
    pub fn read_until_delimiter(&mut self) -> Result<()> {
        self.token.value.clear();
        let mut byte = self.source.next_byte()?;
        while !is_token_delimiter(byte) {
            self.token.value.push(byte);
            if self.source.is_eof() {
                break;
            }
            byte = self.source.next_byte()?;
        }
        if is_token_delimiter(byte) {
            self.source.unread(1)?;
        }
        Ok(())
    }

    /// `findKeyword(Keyword)`: skips tokens up to the keyword.
    pub fn find_keyword(&mut self, keyword: Keyword) -> Result<bool> {
        self.next_token()?;
        while self.token.token_type != TokenType::Eof && !self.token.is_keyword(keyword) {
            self.next_token()?;
        }
        Ok(self.token.is_keyword(keyword))
    }

    pub fn skip_spaces(&mut self, skip_comments: bool) -> Result<()> {
        let start = self.source.position();
        while self.skip_single_space(skip_comments)? {}
        self.consume_budget(self.source.position() - start)
    }

    pub(super) fn skip_single_space(&mut self, skip_comments: bool) -> Result<bool> {
        if self.source.is_eof() {
            return Ok(false);
        }
        let byte = self.source.next_byte()?;
        if is_space(byte) {
            return Ok(true);
        }
        if byte == b'%' && skip_comments {
            self.skip_comment()?;
            return Ok(true);
        }
        self.source.unread(1)?;
        Ok(false)
    }

    fn skip_comment(&mut self) -> Result<()> {
        while !self.source.is_eof() {
            let byte = self.source.next_byte()?;
            if byte == b'\n' {
                break;
            }
            if byte == b'\r' || (self.form_feed_ends_comment && byte == 0x0C) {
                if self.source.next_byte()? != b'\n' {
                    self.source.unread(1)?;
                }
                break;
            }
        }
        Ok(())
    }

    /// `isDigit()`: looks at the next byte.
    pub fn is_digit(&mut self) -> Result<bool> {
        Ok(self.source.peek()?.is_some_and(is_digit))
    }

    fn decode_ascii85(&mut self, data: Box<dyn ByteStream>, length: usize) -> Result<()> {
        let mut decoder = Ascii85Decode::new(data, OutputMeter::new(&Arc::default()));
        let mut buffer = vec![0; length];
        let read = decoder.read_buffer(&mut buffer)?;
        self.token.contains_only_hex = false;
        self.token.hex_count = 0;
        buffer.truncate(read.unwrap_or(0));
        self.token.value = buffer;
        Ok(())
    }

    fn read_word(&mut self) -> Result<()> {
        self.token.value.clear();
        while !self.source.is_eof() {
            let byte = self.source.next_byte()?;
            if is_token_delimiter(byte) {
                self.source.unread(1)?;
                break;
            }
            self.token.value.push(byte);
        }
        Ok(())
    }

    pub fn next_token(&mut self) -> Result<()> {
        self.skip_spaces(true)?;
        if self.source.is_eof() {
            self.token.token_type = TokenType::Eof;
            return Ok(());
        }
        let start = self.source.position();
        self.read_token()?;
        self.consume_budget(self.source.position() - start)
    }

    fn read_token(&mut self) -> Result<()> {
        self.token.token_type = TokenType::None;
        match self.source.next_byte()? {
            b'(' => {
                self.token.token_type = TokenType::LitString;
                self.read_lit_string()?;
            }
            b')' => {}
            b'<' => match self.source.next_byte()? {
                b'<' => self.token.token_type = TokenType::OpenDict,
                b'~' => {
                    self.token.token_type = TokenType::HexString;
                    S::read_ascii85(self)?;
                }
                _ => {
                    self.source.unread(1)?;
                    self.token.token_type = TokenType::HexString;
                    self.read_hex_string()?;
                }
            },
            b'>' => {
                let byte = self.source.next_byte()?;
                if byte != b'>' {
                    return Err(self.error(&format!("Unknown symbol {} after '>'", byte as i8)));
                }
                self.token.token_type = TokenType::CloseDict;
            }
            b'[' => self.token.token_type = TokenType::OpenArray,
            b']' => self.token.token_type = TokenType::CloseArray,
            b'{' => {
                if self.is_ps_parser {
                    self.token.token_type = TokenType::StartProc;
                }
            }
            b'}' => {
                if self.is_ps_parser {
                    self.token.token_type = TokenType::EndProc;
                }
            }
            b'/' => {
                self.token.token_type = TokenType::Name;
                self.read_name()?;
            }
            b'0'..=b'9' | b'.' => {
                self.source.unread(1)?;
                self.read_number()?;
            }
            b'+' => self.read_number()?,
            b'-' => {
                self.read_number()?;
                self.token.integer = self.token.integer.wrapping_neg();
                self.token.real = -self.token.real;
            }
            _ => {
                self.source.unread(1)?;
                self.read_word()?;
                self.token.set_keyword();
            }
        }
        Ok(())
    }

    /// `getLine()`: the line is the token value afterwards. Without an EOL at
    /// the end of the source the last byte is lost.
    pub(super) fn read_line(&mut self) -> Result<&[u8]> {
        self.token.value.clear();
        let mut byte = self.source.next_byte()?;
        while !self.source.is_eof() && !is_eol(byte) {
            self.token.value.push(byte);
            byte = self.source.next_byte()?;
        }
        Ok(&self.token.value)
    }

    fn read_hex_string(&mut self) -> Result<()> {
        self.token.value.clear();
        let mut contains_only_hex = true;
        let mut hex_count = 0;
        let mut high_nibble = None;
        while !self.source.is_eof() {
            let byte = self.source.next_byte()?;
            if byte == b'>' {
                if let Some(high) = high_nibble {
                    self.token.value.push(high << 4);
                }
                break;
            }
            if is_space(byte) {
                continue;
            }
            hex_count += 1;
            let digit = decode_lo_hex(byte);
            if digit >= 16 {
                contains_only_hex = false;
            } else if let Some(high) = high_nibble.take() {
                self.token.value.push((high << 4) + digit);
            } else {
                high_nibble = Some(digit);
            }
        }
        self.token.contains_only_hex = contains_only_hex;
        self.token.hex_count = hex_count;
        Ok(())
    }

    /// `readNumber()`: digits and dots only. Anything that is not a number
    /// counts as the largest one.
    pub fn read_number(&mut self) -> Result<()> {
        self.token.value.clear();
        self.token.token_type = TokenType::Integer;
        let mut radix = Some(10);
        while !self.source.is_eof() {
            let byte = self.source.next_byte()?;
            match byte {
                b'0'..=b'9' => self.token.value.push(byte),
                b'.' => {
                    self.token.token_type = TokenType::Real;
                    self.token.value.push(byte);
                }
                b'#' if self.is_ps_parser => {
                    if self.token.token_type == TokenType::Integer {
                        // `Integer.parseInt`
                        radix = self
                            .parse_integer(10)
                            .filter(|&radix| i32::try_from(radix).is_ok());
                        if radix.is_none() {
                            break;
                        }
                    }
                    self.token.value.clear();
                }
                _ => {
                    self.source.unread(1)?;
                    break;
                }
            }
        }
        let number = if self.token.token_type == TokenType::Integer {
            radix
                .and_then(|radix| u32::try_from(radix).ok())
                .filter(|radix| (2..=36).contains(radix))
                .and_then(|radix| self.parse_integer(radix))
                .map(|value| (value, value as f64))
        } else {
            self.parse_real().map(|value| (java_round(value), value))
        };
        (self.token.integer, self.token.real) = number.unwrap_or((i64::MAX, f64::MAX));
        Ok(())
    }

    fn parse_integer(&self, radix: u32) -> Option<i64> {
        i64::from_str_radix(std::str::from_utf8(&self.token.value).ok()?, radix).ok()
    }

    fn parse_real(&self) -> Option<f64> {
        std::str::from_utf8(&self.token.value).ok()?.parse().ok()
    }

    fn read_lit_string(&mut self) -> Result<()> {
        self.token.value.clear();
        let mut depth = 0u64;
        let mut append = true;
        let mut byte = self.source.next_byte()?;
        while !self.source.is_eof() {
            match byte {
                b'\\' => self.read_escape(append)?,
                b')' if depth == 0 => return Ok(()),
                _ => {
                    match byte {
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    self.append(byte, append);
                }
            }
            byte = self.source.next_byte()?;
            append = append && self.token.value.len() <= MAX_STRING_LENGTH;
        }
        Ok(())
    }

    fn read_escape(&mut self, append: bool) -> Result<()> {
        match self.source.next_byte()? {
            b'n' => self.append(b'\n', append),
            b'r' => self.append(b'\r', append),
            b't' => self.append(b'\t', append),
            b'b' => self.append(8, append),
            b'f' => self.append(12, append),
            digit @ b'0'..=b'7' => {
                if !self.is_ps_parser {
                    let mut value = u16::from(digit - b'0');
                    for _ in 1..3 {
                        let digit = self.source.next_byte()?;
                        if !matches!(digit, b'0'..=b'7') {
                            self.source.unread(1)?;
                            break;
                        }
                        value = (value << 3) + u16::from(digit - b'0');
                    }
                    self.append(value as u8, append);
                }
            }
            b'\n' => {}
            b'\r' => {
                if self.source.next_byte()? != b'\n' {
                    self.source.unread(1)?;
                }
            }
            other => self.append(other, append),
        }
        Ok(())
    }

    fn read_name(&mut self) -> Result<()> {
        self.token.value.clear();
        while !self.source.is_eof() {
            let byte = self.source.next_byte()?;
            if is_token_delimiter(byte) {
                self.source.unread(1)?;
                break;
            }
            if byte != b'#' || self.is_ps_parser {
                self.token.value.push(byte);
                continue;
            }
            let at_eof = self.source.is_eof();
            let high = self.source.next_byte()?;
            if at_eof {
                // a buffered source goes back to the same `#` here, forever
                return Err(Error::Limit("name that ends with #"));
            }
            // whitespace counts as a hex digit with the value 17
            if self.source.is_eof() || decode_lo_hex(high) == NOT_HEX {
                self.token.value.push(byte);
                self.source.unread(1)?;
                continue;
            }
            let low = self.source.next_byte()?;
            if self.source.is_eof() || decode_lo_hex(low) == NOT_HEX {
                self.token.value.extend([byte, high]);
                self.source.unread(1)?;
            } else {
                let code = (decode_lo_hex(high) << 4).wrapping_add(decode_lo_hex(low));
                self.token.value.push(code);
            }
        }
        Ok(())
    }
}

/// `Math.round(double)` of a number that is not negative.
fn java_round(value: f64) -> i64 {
    let floor = value.floor();
    let rounded = if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    };
    rounded as i64
}

impl TokenSource for SeekableInput {
    fn read_ascii85(parser: &mut BaseParser<Self>) -> Result<()> {
        let start = parser.source.offset();
        let mut end = parser.source.stream_length();
        let mut byte = parser.source.next_byte()?;
        while !parser.source.is_eof() {
            if byte == b'~' && parser.source.peek()? == Some(b'>') {
                end = parser.source.offset() - 1;
                parser.source.next_byte()?;
                break;
            }
            byte = parser.source.next_byte()?;
        }
        let data = parser.source.source().stream(start, end - start)?;
        let length = usize::try_from(end - start).unwrap_or(0);
        parser.decode_ascii85(Box::new(SeekableInput::new(data)), length)
    }

    fn error_message(&self, message: &str) -> String {
        format!("{message}(offset = {})", self.current_offset())
    }

    fn position(&self) -> i64 {
        self.offset()
    }
}

impl TokenSource for BufferedStream {
    fn read_ascii85(parser: &mut BaseParser<Self>) -> Result<()> {
        let mut data = Vec::new();
        let mut byte = parser.source.next_byte()?;
        while !parser.source.is_eof() && (byte != b'~' || parser.source.peek()? != Some(b'>')) {
            data.push(byte);
            byte = parser.source.next_byte()?;
        }
        parser.source.next_byte()?;
        let mut length = ASCII85_BUFFER_SIZE;
        while length <= data.len() {
            length *= 2;
        }
        let data = ByteSource::new(data.into(), SourceKind::Memory);
        parser.decode_ascii85(Box::new(SeekableInput::new(data)), length)
    }

    fn error_message(&self, message: &str) -> String {
        message.to_owned()
    }

    fn position(&self) -> i64 {
        0
    }
}

impl BaseParser<BufferedStream> {
    /// `CMapBaseParser`: a tokenizer for PostScript in which a form feed ends a
    /// comment.
    pub fn new_cmap(source: BufferedStream) -> Self {
        BaseParser {
            form_feed_ends_comment: true,
            ..Self::new_postscript(source)
        }
    }
}

impl BaseParser<SeekableInput> {
    /// `findKeyword(Keyword, int)`: gives up after `lookup_size` bytes.
    pub(super) fn find_keyword_within(
        &mut self,
        keyword: Keyword,
        lookup_size: i64,
    ) -> Result<bool> {
        let end = (self.source.offset() + lookup_size).min(self.source.stream_length());
        self.next_token()?;
        while self.token.token_type != TokenType::Eof
            && !self.token.is_keyword(keyword)
            && self.source.offset() < end
        {
            self.next_token()?;
        }
        Ok(self.token.is_keyword(keyword))
    }

    pub(super) fn is_next_byte_eol(&mut self) -> Result<bool> {
        Ok(self.source.peek()?.is_some_and(is_eol))
    }

    pub(super) fn skip_single_eol(&mut self) -> Result<()> {
        let mut byte = self.source.next_byte()?;
        if byte == b'\r' {
            byte = self.source.next_byte()?;
        }
        if byte != b'\n' {
            self.source.unread(1)?;
        }
        Ok(())
    }

    pub(super) fn skip_expected_character(&mut self, expected: u8) -> Result<()> {
        let byte = self.source.next_byte()?;
        if byte != expected {
            return Err(Error::Io(format!(
                "Unexpected character: expected {} but got {}(offset = {})",
                char::from(expected),
                char::from(byte),
                self.source.current_offset() - 1
            )));
        }
        Ok(())
    }
}
