// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CMapParser.java

use std::sync::Arc;

use vera_parser::filter::BufferedStream;
use vera_parser::parser::{BaseParser, Token, TokenType};
use vera_parser::source::{ByteSource, SeekableInput};
use vera_parser::{Error, Result};

use super::builder::{CMapBuilder, unicode_text};
use super::{CMap, number_from_bytes, predefined_cmap};
use crate::postscript::{PsObject, PsParser};

/// Text of the first code in a `bfrange` entry, in bytes.
const MAX_RANGE_TEXT: usize = 1 << 16;

pub(super) fn parse(source: ByteSource) -> Result<CMap> {
    let budget = Arc::clone(source.budget());
    let stream = BufferedStream::new(Box::new(SeekableInput::new(source)))?;
    let mut parser = CMapParser {
        parser: PsParser::with_base(BaseParser::new_cmap(stream), &budget),
        last_name: None,
        builder: CMapBuilder::new(&budget),
    };
    parser.parse()?;
    Ok(parser.finish())
}

struct CMapParser {
    parser: PsParser,
    /// The last name or operator before the current object.
    last_name: Option<String>,
    builder: CMapBuilder,
}

impl CMapParser {
    /// The original looks at the current token while the parser has read ahead
    /// by up to two tokens. Both `usecmap` and the lists depend on it.
    fn parse(&mut self) -> Result<()> {
        self.parser.base_mut().skip_spaces(true)?;
        let mut object = self.parser.next_object()?;
        while self.token().token_type != TokenType::Eof {
            self.process_object(&object)?;
            object = self.parser.next_object()?;
        }
        Ok(())
    }

    fn token(&self) -> &Token {
        self.parser.base().token()
    }

    fn next_token(&mut self) -> Result<&Token> {
        self.parser.base_mut().next_token()?;
        Ok(self.token())
    }

    fn process_object(&mut self, object: &PsObject) -> Result<()> {
        if matches!(object, PsObject::Integer(_)) {
            let length = self.token().integer as i32;
            let next_object = self.parser.next_object()?;
            if self.token().token_type != TokenType::Keyword || !self.process_list(length)? {
                self.parser.execute(object)?;
                self.parser.execute(&next_object)?;
            }
            return Ok(());
        }
        if !object.is_name() {
            return self.parser.execute(object);
        }
        if self.token().bytes() == b"usecmap" {
            if let Some(cmap) = self.last_name.as_deref().and_then(predefined_cmap) {
                self.builder.use_cmap(cmap)?;
            }
        } else {
            self.parser.execute(object)?;
            self.last_name = object.string();
        }
        Ok(())
    }

    /// False if the current token does not start a list.
    fn process_list(&mut self, length: i32) -> Result<bool> {
        let Some(kind) = self.token().bytes().strip_prefix(b"begin") else {
            return Ok(false);
        };
        let read_entry = match kind {
            b"codespacerange" => Self::read_code_space_range,
            b"cidrange" => Self::read_cid_range,
            b"notdefrange" => Self::read_not_def_range,
            b"cidchar" => Self::read_cid_char,
            b"notdefchar" => Self::read_not_def_char,
            b"bfchar" => Self::read_unicode_char,
            b"bfrange" => Self::read_unicode_range,
            // an empty list may have any name
            _ if length > 0 => return Ok(false),
            _ => |_: &mut Self| Ok(()),
        };
        for _ in 0..length {
            read_entry(self)?;
        }
        self.next_token()?;
        Ok(true)
    }

    fn read_code_space_range(&mut self) -> Result<()> {
        let begin = self.next_hex_string("codespacerange list")?;
        let end = self.next_hex_string("codespacerange list")?;
        self.builder.add_code_space(&begin, &end)
    }

    fn read_cid_range(&mut self) -> Result<()> {
        let start = self.next_code("cidrange list")?;
        let end = self.next_code("cidrange list")?;
        let cid = self.next_cid("cidrange list")?;
        self.builder.add_cid_range(start, end, cid)
    }

    fn read_not_def_range(&mut self) -> Result<()> {
        let start = self.next_code("notdef list")?;
        let end = self.next_code("notdef list")?;
        let cid = self.next_cid("notdef list")?;
        self.builder.add_not_def_range(start, end, cid)
    }

    fn read_cid_char(&mut self) -> Result<()> {
        let code = self.next_code("cidchar")?;
        let cid = self.next_cid("cidchar")?;
        self.builder.add_cid_range(code, code, cid)
    }

    fn read_not_def_char(&mut self) -> Result<()> {
        let code = self.next_code("notdefchar")?;
        let cid = self.next_cid("notdefchar")?;
        self.builder.add_not_def_range(code, code, cid)
    }

    fn read_unicode_char(&mut self) -> Result<()> {
        let code = self.next_code("bfchar")?;
        let text = self.next_unicode_text()?;
        self.builder.add_unicode_char(code, text)
    }

    fn read_unicode_range(&mut self) -> Result<()> {
        let begin = self.next_hex_string("bfrange")?;
        let end = self.next_hex_string("bfrange")?;
        let end = unicode_range_end(&begin, &end)?;
        let begin = number_from_bytes(&begin);
        let token = self.next_token()?;
        if token.token_type == TokenType::OpenArray {
            for code in begin..=end {
                let text = self.next_unicode_text()?;
                self.builder.add_unicode_char(code as i32, text)?;
            }
            self.next_token()?;
            return Ok(());
        }
        // the token may have any type, some keep the value of an earlier one
        let text = token.bytes().to_vec();
        if text.len() > MAX_RANGE_TEXT {
            return Err(Error::Limit("text length in a CMap"));
        }
        if text.is_empty() {
            return Ok(());
        }
        self.builder.add_unicode_range(begin, end, &text)
    }

    fn next_hex_string(&mut self, place: &str) -> Result<Vec<u8>> {
        let token = self.next_token()?;
        if token.token_type != TokenType::HexString {
            return Err(invalid_entry(place));
        }
        Ok(token.bytes().to_vec())
    }

    fn next_code(&mut self, place: &str) -> Result<i32> {
        Ok(number_from_bytes(&self.next_hex_string(place)?) as i32)
    }

    fn next_cid(&mut self, place: &str) -> Result<i32> {
        let token = self.next_token()?;
        if token.token_type != TokenType::Integer {
            return Err(invalid_entry(place));
        }
        Ok(token.integer as i32)
    }

    fn next_unicode_text(&mut self) -> Result<String> {
        let token = self.next_token()?;
        match token.token_type {
            TokenType::Name => Ok(token.value()),
            TokenType::HexString => Ok(unicode_text(token.bytes())),
            _ => Err(invalid_entry("bfchar")),
        }
    }

    fn finish(mut self) -> CMap {
        let string = |key| self.parser.user_dict_entry(key)?.string();
        let integer = |key| {
            let entry = self.parser.user_dict_entry(key);
            entry.and_then(PsObject::integer).unwrap_or(0) as i32
        };
        self.builder.set_name(string("CMapName"));
        self.builder.set_registry(string("Registry"));
        self.builder.set_ordering(string("Ordering"));
        self.builder.set_w_mode(integer("WMode"));
        self.builder.set_supplement(integer("Supplement"));
        self.builder.build()
    }
}

fn invalid_entry(place: &str) -> Error {
    Error::io(format!("CMap contains invalid entry in {place}"))
}

/// `getBfrangeEndFromBytes`: the last byte of `end` behind all other bytes of
/// `begin`, calculated with 32 bit shifts.
fn unicode_range_end(begin: &[u8], end: &[u8]) -> Result<i64> {
    let length = begin.len().max(end.len());
    if length == 0 {
        return Err(Error::runtime("bfrange without codes"));
    }
    let begin = std::iter::repeat_n(&0, length - begin.len()).chain(begin);
    let last = end.last().copied().unwrap_or(0);
    Ok(begin
        .zip((0..length as u32).rev())
        .map(|(byte, position)| {
            if position == 0 {
                (last, 0)
            } else {
                (*byte, position)
            }
        })
        .fold(0, |number, (byte, position)| {
            let part = i32::from(byte).wrapping_shl(position.wrapping_mul(8));
            number.wrapping_add(i64::from(part))
        }))
}
