// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/font/type3/PDType3Font.java,
// Type3CharProcParser.java

use vera_parser::Error;
use vera_parser::Result;
use vera_parser::cos::{CosDictionary, CosObject, CosType, FilterFlags};
use vera_parser::filter::BufferedStream;
use vera_parser::parser::{BaseParser, TokenType};
use vera_parser::stream::ByteStream;

use super::PdFont;

/// A font whose glyphs are content streams.
#[derive(Debug, Clone, Copy)]
pub struct PdType3Font<'a>(pub(super) &'a PdFont);

impl PdType3Font<'_> {
    /// `getCharProcDict()`: `CharProcs`, a dictionary or a stream.
    pub fn char_procs(self) -> Result<Option<CosObject>> {
        let char_procs = self.0.entry("CharProcs").direct_base();
        match char_procs.cos_type() {
            CosType::Undefined => Ok(None),
            CosType::Dictionary | CosType::Stream => Ok(Some(char_procs)),
            _ => Err(Error::runtime("CharProcs is not a dictionary")),
        }
    }

    /// The object for `getResources()`: an empty dictionary if the font has none.
    pub fn resources(self) -> CosObject {
        let resources = self.0.entry("Resources");
        match resources.cos_type() {
            CosType::Dictionary => resources.direct_base(),
            _ => CosDictionary::new().into(),
        }
    }

    /// The name `Encoding` gives to a code.
    pub fn char_name(self, code: i32) -> Option<String> {
        self.0.encoding().name(code).map(str::to_owned)
    }

    fn char_proc(self, code: i32) -> Result<CosObject> {
        let char_procs = self.char_procs()?;
        Ok(char_procs
            .zip(self.0.encoding().name(code))
            .and_then(|(char_procs, name)| char_procs.key(vera_parser::cos::Name::from(name)))
            .unwrap_or_default())
    }

    pub(super) fn contains_char_string(self, code: i32) -> Result<bool> {
        Ok(!self.char_proc(code)?.is_empty())
    }

    /// -1 if the glyph has no stream or it does not start with a width.
    pub(super) fn width_from_char_proc(self, code: i32) -> Result<f32> {
        let width = match self.char_proc(code)?.data(FilterFlags::Decode) {
            Ok(Some(data)) => read_width(data),
            Ok(None) => return Ok(-1.0),
            Err(error) => Err(error),
        };
        match width {
            Err(error) if error.is_io() => Ok(-1.0),
            width => width.map(|width| width as f32),
        }
    }
}

/// `Type3CharProcParser`: the first operand of `d0` or `d1`. For `d0` the
/// type of the operands does not matter, a missing number is -1.
fn read_width(data: Box<dyn ByteStream>) -> Result<f64> {
    let mut parser = BaseParser::new(BufferedStream::new(data)?);
    parser.next_token()?;
    let width = match parser.token().token_type {
        TokenType::Integer | TokenType::Real => parser.token().real,
        _ => -1.0,
    };
    let is_operator = |parser: &BaseParser<BufferedStream>, name: &[u8]| {
        parser.token().token_type == TokenType::Keyword && parser.token().bytes() == name
    };
    parser.next_token()?;
    parser.next_token()?;
    if is_operator(&parser, b"d0") {
        return Ok(width);
    }
    for _ in 0..4 {
        parser.next_token()?;
    }
    if is_operator(&parser, b"d1") {
        Ok(width)
    } else {
        Err(Error::io("Can't parse type 3 char proc"))
    }
}
