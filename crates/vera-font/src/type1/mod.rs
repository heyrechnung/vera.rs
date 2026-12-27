// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: Type1FontProgram.java

//! Type 1 font programs.

mod eexec;
mod private_parser;

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use vera_parser::cos::char_table::is_space;
use vera_parser::limits::{Budget, Memory};
use vera_parser::parser::TokenType;
use vera_parser::source::ByteSource;
use vera_parser::stream::{ByteStream, ParserStream};
use vera_parser::{Error, Result};

use crate::postscript::{PsObject, PsParser};
use crate::program::{FontProgram, not_parsed};
use crate::tables::STANDARD_ENCODING;
use eexec::EexecDecode;
use private_parser::{DEFAULT_FONT_MATRIX, Type1PrivateParser};

const NOTDEF: &str = ".notdef";
const MAX_TO_EXECUTE_DEPTH: usize = 64;
const ENCODING_SIZE: usize = 256;

/// `OPERATORS_KEYWORDS`: other operators are only looked up in the user
/// dictionary.
const OPERATORS: [&[u8]; 31] = [
    b"abs",
    b"floor",
    b"mod",
    b"add",
    b"idiv",
    b"mul",
    b"div",
    b"neg",
    b"sub",
    b"ceiling",
    b"round",
    b"copy",
    b"exch",
    b"pop",
    b"dup",
    b"index",
    b"roll",
    b"clear",
    b"count",
    b"mark",
    b"cleartomark",
    b"counttomark",
    b"dict",
    b"begin",
    b"length",
    b"def",
    b"load",
    b"array",
    b"put",
    b"for",
    b"StandardEncoding",
];

#[derive(Debug)]
pub struct Type1FontProgram {
    error: Option<Error>,
    encoding: Vec<Option<String>>,
    /// Kept if parsing fails later.
    glyph_widths: Option<HashMap<String, i32>>,
    memory: Arc<Memory>,
}

impl Type1FontProgram {
    /// The constructor and `parseFont()`. An error of the constructor means
    /// that there is no program at all.
    pub fn parse(stream: Box<dyn ByteStream>, budget: &Arc<Budget>) -> Result<Self> {
        let mut parser = PsParser::new(stream, budget)?;
        let mut program = Type1FontProgram {
            error: None,
            encoding: vec![None; ENCODING_SIZE],
            glyph_widths: None,
            memory: Arc::new(Memory::new(budget)),
        };
        program.error = program.parse_font(&mut parser).err();
        Ok(program)
    }

    fn parse_font(&mut self, parser: &mut PsParser) -> Result<()> {
        parser.base_mut().skip_spaces(true)?;
        loop {
            let object = parser.next_object()?;
            // an integer directly before the end is lost
            if parser.base().token().token_type == TokenType::Eof {
                break;
            }
            if object.is_name() && object.string().as_deref() == Some("eexec") {
                self.glyph_widths = read_private_part(parser, &self.memory)?;
            } else {
                execute(parser, &object, 0)?;
            }
        }
        self.initialize_encoding(parser);
        if self.glyph_widths.is_none() {
            return Err(Error::io("Type 1 font doesn't contain charstrings."));
        }
        Ok(())
    }

    fn initialize_encoding(&mut self, parser: &PsParser) {
        let Some(encoding) = parser.user_dict_entry("Encoding") else {
            return;
        };
        if let Some(items) = parser.array_items(encoding) {
            for (name, item) in self.encoding.iter_mut().zip(items) {
                *name = Some(item.string().unwrap_or_default());
            }
        } else if encoding.is_name() && encoding.string().as_deref() == Some("StandardEncoding") {
            self.encoding = STANDARD_ENCODING
                .iter()
                .map(|name| Some((*name).to_owned()))
                .collect();
        }
    }

    /// `getGlyph(int)`
    fn glyph(&self, code: usize) -> Option<&str> {
        match self.encoding.get(code) {
            Some(name) => name.as_deref(),
            None => Some(NOTDEF),
        }
    }

    fn widths(&self) -> Result<&HashMap<String, i32>> {
        self.glyph_widths.as_ref().ok_or_else(not_parsed)
    }
}

/// `toExecute`
fn execute(parser: &mut PsParser, object: &PsObject, depth: usize) -> Result<()> {
    if depth >= MAX_TO_EXECUTE_DEPTH {
        return Err(Error::io("Error in PostScript parsing"));
    }
    if let PsObject::Operator(operator) = object
        && !OPERATORS.contains(&operator.as_bytes())
    {
        return match parser.user_dict_entry(&operator.value()).cloned() {
            Some(entry) => execute(parser, &entry, depth + 1),
            None => Ok(()),
        };
    }
    parser.execute(object)
}

fn read_private_part(
    parser: &mut PsParser,
    memory: &Arc<Memory>,
) -> Result<Option<HashMap<String, i32>>> {
    let source = parser.base_mut().source_mut();
    while !source.is_eof() {
        let byte = source.next_byte()?;
        if !is_space(byte) || byte == 0 {
            source.unread(1)?;
            break;
        }
    }
    let encoded = source.stream_until_token(b"cleartomark")?;
    let font_matrix = font_matrix(parser)?;
    let decoded = ByteSource::from_stream(&mut EexecDecode::new(encoded), parser.budget())?;
    Type1PrivateParser::new(decoded, font_matrix, memory).parse()
}

fn font_matrix(parser: &PsParser) -> Result<[f64; 6]> {
    let Some(items) = parser
        .user_dict_entry("FontMatrix")
        .and_then(|object| parser.array_items(object))
    else {
        return Ok(DEFAULT_FONT_MATRIX);
    };
    let mut matrix = [0.0; 6];
    let numbers = items.iter().filter(|item| item.is_number());
    for (index, number) in numbers.filter_map(PsObject::real).enumerate() {
        *matrix
            .get_mut(index)
            .ok_or_else(|| Error::runtime("Font matrix has more than 6 numbers"))? = number;
    }
    Ok(matrix)
}

impl FontProgram for Type1FontProgram {
    fn parse_error(&self) -> Option<&Error> {
        self.error.as_ref()
    }

    fn is_successful_parsing(&self) -> bool {
        self.error.is_none()
    }

    fn width(&self, code: i32) -> Result<f32> {
        let width = usize::try_from(code)
            .ok()
            .zip(self.glyph_widths.as_ref())
            .and_then(|(code, widths)| widths.get(self.glyph(code)?));
        Ok(width.map_or(-1.0, |width| *width as f32))
    }

    fn glyph_width(&self, glyph_name: &str) -> Result<f32> {
        let width = self.widths()?.get(glyph_name);
        Ok(width.map_or(-1.0, |width| *width as f32))
    }

    fn contains_code(&self, code: i32) -> Result<bool> {
        let code = usize::try_from(code).map_err(|_| Error::runtime("Negative character code"))?;
        match self.glyph(code) {
            Some(name) => self.contains_glyph(name),
            None => Ok(false),
        }
    }

    fn contains_glyph(&self, glyph_name: &str) -> Result<bool> {
        Ok(glyph_name != NOTDEF
            && self
                .glyph_widths
                .as_ref()
                .is_some_and(|widths| widths.contains_key(glyph_name)))
    }

    fn contains_cid(&self, _cid: i32) -> Result<bool> {
        Ok(false)
    }

    fn glyph_name(&self, code: i32) -> Result<Option<&str>> {
        Ok(usize::try_from(code)
            .ok()
            .and_then(|code| self.encoding.get(code)?.as_deref()))
    }

    fn cid_list(&self) -> Result<Vec<i32>> {
        Ok(Vec::new())
    }

    fn char_set(&self) -> Result<BTreeSet<&str>> {
        Ok(self.widths()?.keys().map(String::as_str).collect())
    }
}
