// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/parser/Token.java

use crate::java::decode_latin1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TokenType {
    #[default]
    None,
    Keyword,
    Integer,
    Real,
    LitString,
    HexString,
    Name,
    OpenArray,
    CloseArray,
    OpenDict,
    CloseDict,
    Eof,
    StartProc,
    EndProc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keyword {
    Null,
    True,
    False,
    Stream,
    EndStream,
    Obj,
    EndObj,
    R,
    N,
    F,
    Xref,
    StartXref,
    Trailer,
}

impl Keyword {
    pub fn from_bytes(word: &[u8]) -> Option<Self> {
        Some(match word {
            b"null" => Keyword::Null,
            b"true" => Keyword::True,
            b"false" => Keyword::False,
            b"stream" => Keyword::Stream,
            b"endstream" => Keyword::EndStream,
            b"obj" => Keyword::Obj,
            b"endobj" => Keyword::EndObj,
            b"R" => Keyword::R,
            b"n" => Keyword::N,
            b"f" => Keyword::F,
            b"xref" => Keyword::Xref,
            b"startxref" => Keyword::StartXref,
            b"trailer" => Keyword::Trailer,
            _ => return None,
        })
    }
}

/// The last token read. A parser reuses one token: fields that do not belong
/// to the current type keep their old values, which some callers rely on.
#[derive(Debug, Clone)]
pub struct Token {
    pub token_type: TokenType,
    /// `None` for an unknown word.
    pub keyword: Option<Keyword>,
    pub integer: i64,
    pub real: f64,
    pub(super) value: Vec<u8>,
    pub contains_only_hex: bool,
    pub hex_count: i64,
}

impl Default for Token {
    fn default() -> Self {
        Token {
            token_type: TokenType::None,
            keyword: None,
            integer: 0,
            real: 0.0,
            value: Vec::new(),
            contains_only_hex: true,
            hex_count: 0,
        }
    }
}

impl Token {
    /// `getByteValue()`
    pub fn bytes(&self) -> &[u8] {
        &self.value
    }

    /// `getValue()`: the bytes as ISO-8859-1.
    pub fn value(&self) -> String {
        decode_latin1(&self.value)
    }

    pub fn is_keyword(&self, keyword: Keyword) -> bool {
        self.token_type == TokenType::Keyword && self.keyword == Some(keyword)
    }

    pub(super) fn set_keyword(&mut self) {
        self.token_type = TokenType::Keyword;
        self.keyword = Keyword::from_bytes(&self.value);
    }
}
