// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/parser/PDFStreamParser.java,
// org/verapdf/operator, getInlineImageKey of org/verapdf/pd/images/PDInlineImage.java

use std::fmt;
use std::sync::Arc;

use super::base_parser::is_digit;
use super::cos_parser::{CosParser, STRING_BYTES};
use super::operators::is_known_operator;
use super::token::TokenType;
use crate::cos::char_table::is_space;
use crate::cos::{CosDictionary, CosObject, CosString, CosValue, Name};
use crate::filter::BufferedStream;
use crate::java::decode_latin1;
use crate::limits::{Budget, Memory};
use crate::source::{ByteSource, SourceKind};
use crate::stream::{ByteStream, ParserStream};
use crate::{Error, Result};

/// Steps for a check for the end of an inline image inside such a check. Each
/// one reads several tokens and can start more than one other.
const NESTED_IMAGE_CHECK_STEPS: u64 = 100;

/// Estimated bytes of a token in a list that grows.
const TOKEN_BYTES: usize = 160;

/// The name of an operator. It can be anything in a damaged content stream.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Operator(String);

impl Operator {
    /// `getOperator()`
    pub fn name(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Operator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PDFOperator{{{}}}", self.name())
    }
}

/// `InlineImageOperator`: `BI` up to `EI`, or a lone `ID` without parameters.
#[derive(Debug, Clone)]
pub struct InlineImage {
    pub parameters: Option<CosDictionary>,
    /// `None` if `BI` is followed by another `BI`.
    pub data: Option<ByteSource>,
}

#[derive(Debug, Clone)]
pub enum ContentToken {
    Object(CosObject),
    Operator(Operator),
    /// The operator `BI`, `parameters` is set.
    BeginImage(InlineImage),
    /// The operator `ID` outside of an inline image.
    ImageData(InlineImage),
}

impl ContentToken {
    /// The name of any of the operators.
    pub fn operator(&self) -> Option<&str> {
        match self {
            ContentToken::Object(_) => None,
            ContentToken::Operator(operator) => Some(operator.name()),
            ContentToken::BeginImage(_) => Some("BI"),
            ContentToken::ImageData(_) => Some("ID"),
        }
    }

    fn from_word(word: &[u8]) -> Self {
        ContentToken::Operator(Operator(decode_latin1(word)))
    }
}

/// `PDFStreamParser`: reads the operators and operands of a content stream.
pub struct PdfStreamParser {
    memory: Arc<Memory>,
    parser: CosParser<'static, BufferedStream>,
    image_count: u64,
    last_image: LastImage,
}

/// `Length` of the inline image that started last.
struct LastImage {
    number: u64,
    length: Option<i64>,
}

impl PdfStreamParser {
    pub fn new(content: Box<dyn ByteStream>, budget: &Arc<Budget>) -> Result<Self> {
        let memory = Arc::new(Memory::new(budget));
        let content = BufferedStream::new(content)?;
        Ok(PdfStreamParser {
            parser: CosParser::with_memory(content, &memory),
            memory,
            image_count: 0,
            last_image: LastImage {
                number: 0,
                length: Some(0),
            },
        })
    }

    /// The memory for the tokens that this parser returned. The caller can
    /// release it after a token was dropped.
    pub fn memory(&self) -> &Arc<Memory> {
        &self.memory
    }

    /// `parseTokens()`: after an error `tokens` holds what was read before it.
    pub fn parse_tokens(&mut self, tokens: &mut Vec<ContentToken>) -> Result<()> {
        while let Some(token) = self.parse_next_token()? {
            tokens.push(token);
        }
        Ok(())
    }

    /// `parseNextToken()`: `None` at the end, and also where the content is
    /// broken, for example at a lone `]`.
    pub fn parse_next_token(&mut self) -> Result<Option<ContentToken>> {
        let token = self.read_token()?;
        let heap = match &token {
            Some(ContentToken::Object(object)) => match object.value() {
                CosValue::String(string) => STRING_BYTES + string.as_bytes().len(),
                CosValue::Name(name) => STRING_BYTES + name.as_bytes().len(),
                _ => 0,
            },
            Some(ContentToken::Operator(operator)) => STRING_BYTES + operator.name().len(),
            Some(ContentToken::BeginImage(image) | ContentToken::ImageData(image)) => {
                STRING_BYTES + image.data.as_ref().map_or(0, ByteSource::len)
            }
            None => return Ok(None),
        };
        self.memory.add(TOKEN_BYTES + heap)?;
        Ok(token)
    }

    fn read_token(&mut self) -> Result<Option<ContentToken>> {
        self.parser.base.skip_spaces(true)?;
        let Some(byte) = self.parser.source_mut().peek()? else {
            return Ok(None);
        };
        let object = match byte {
            b'(' => {
                self.parser.base.next_token()?;
                CosString::new(self.parser.base.token.bytes(), false).into()
            }
            b'<' => {
                let input = self.parser.source_mut();
                input.next_byte()?;
                let is_dictionary = input.peek()? == Some(b'<');
                input.unread(1)?;
                if is_dictionary {
                    self.parser.dictionary()?
                } else {
                    self.parser.base.next_token()?;
                    self.parser.hex_string().into()
                }
            }
            b'[' => self.parser.array()?,
            b'/' => self.parser.name()?.map(CosObject::from).unwrap_or_default(),
            b'n' | b't' | b'f' => {
                self.parser.base.read_until_delimiter()?;
                match (byte, self.parser.base.token.bytes()) {
                    (b'n', b"null") => CosObject::null(),
                    (b't' | b'f', b"true") => true.into(),
                    (b't' | b'f', b"false") => false.into(),
                    (_, word) => return Ok(Some(ContentToken::from_word(word))),
                }
            }
            b'.' | b'0'..=b'9' | b'+' | b'-' => {
                self.parser.base.next_token()?;
                let token = &self.parser.base.token;
                if token.token_type == TokenType::Real {
                    token.real.into()
                } else {
                    token.integer.into()
                }
            }
            b'B' => {
                self.parser.base.next_token()?;
                return match self.parser.base.token.bytes() {
                    b"BI" => self.nested(Self::inline_image).map(Some),
                    word => Ok(Some(ContentToken::from_word(word))),
                };
            }
            b'I' => {
                let input = self.parser.source_mut();
                if input.next_byte()? != b'I' || input.next_byte()? != b'D' {
                    return Err(Error::io("Corrupted inline image operator"));
                }
                if input.peek()?.is_some_and(is_space) {
                    input.next_byte()?;
                }
                let data = self.inline_image_data()?;
                return Ok(Some(ContentToken::ImageData(InlineImage {
                    parameters: None,
                    data: Some(data),
                })));
            }
            _ => {
                let operator = self.next_operator()?;
                return Ok(
                    (!operator.is_empty()).then_some(ContentToken::Operator(Operator(operator)))
                );
            }
        };
        Ok(Some(ContentToken::Object(object)))
    }

    /// `nextOperator()`: a digit ends the operator, except in `d0` and `d1`.
    /// Java casts signed bytes to `char`, so 0x80 becomes U+FF80.
    fn next_operator(&mut self) -> Result<String> {
        self.parser.base.skip_spaces(false)?;
        let input = self.parser.source_mut();
        let mut operator = String::with_capacity(8);
        while let Some(next) = input.peek()? {
            if is_space(next) || is_digit(next) || matches!(next, b']' | b'[' | b'<' | b'(' | b'/')
            {
                break;
            }
            let byte = input.next_byte()?;
            let char_code = if byte < 0x80 {
                u32::from(byte)
            } else {
                0xFF00 | u32::from(byte)
            };
            operator.push(char::from_u32(char_code).unwrap_or(char::REPLACEMENT_CHARACTER));
            if byte == b'd' && matches!(input.peek()?, Some(b'0' | b'1')) {
                operator.push(char::from(input.next_byte()?));
            }
        }
        Ok(operator)
    }

    fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.parser.enter()?;
        let result = read(self);
        self.parser.leave();
        result
    }

    fn inline_image(&mut self) -> Result<ContentToken> {
        self.image_count += 1;
        let number = self.image_count;
        self.last_image = LastImage {
            number,
            length: None,
        };
        let mut parameters = CosDictionary::new();
        let mut token = self.parse_next_token()?;
        while let Some(key) = name_of(&token) {
            match self.parse_next_token()? {
                Some(ContentToken::Object(value)) => {
                    parameters.set_key(key, value);
                    if self.last_image.number == number {
                        self.last_image.length = inline_image_length(&parameters).integer();
                    }
                }
                Some(_) => {}
                None => return Err(Error::runtime("Inline image key without a value")),
            }
            token = self.parse_next_token()?;
        }
        match token {
            Some(ContentToken::BeginImage(image) | ContentToken::ImageData(image)) => {
                Ok(ContentToken::BeginImage(InlineImage {
                    parameters: Some(parameters),
                    data: image.data,
                }))
            }
            _ => Err(Error::io(
                "Unexpected token instead of operator in operator parsing",
            )),
        }
    }

    /// `readInlineImage()`: up to `EI` plus whitespace, if a known operator or
    /// an operand follows. Without `EI` the last two bytes are lost.
    fn inline_image_data(&mut self) -> Result<ByteSource> {
        self.parser.source_mut().reset_read_counter();
        let length = self.last_image.length;
        let mut data = Vec::new();
        let input = self.parser.source_mut();
        let mut previous = input.next_byte()?;
        let mut current = input.next_byte()?;
        while !self.parser.source().is_eof() {
            if previous == b'E'
                && current == b'I'
                && length
                    .is_none_or(|length| i64::from(self.parser.source().read_counter()) >= length)
                && self.parser.source_mut().peek()?.is_some_and(is_space)
                && self.is_image_end()?
            {
                break;
            }
            data.push(previous);
            previous = current;
            current = self.parser.source_mut().next_byte()?;
        }
        Ok(ByteSource::new(data.into(), SourceKind::Memory))
    }

    /// `unread(getReadCounter() - readCounter)`: an image inside the one that is
    /// checked resets the counter, then this moves forward.
    fn unread_to(&mut self, counter: i32) -> Result<()> {
        let input = self.parser.source_mut();
        let count = input.read_counter().wrapping_sub(counter);
        if count >= 0 {
            return input.unread(count as usize);
        }
        // fails for positions that Java's buffer does not have
        input.peek_at(count.wrapping_neg())?;
        for _ in count..0 {
            input.next_byte()?;
        }
        Ok(())
    }

    /// `checkInlineImage()`: goes back behind `EI` afterwards.
    fn is_image_end(&mut self) -> Result<bool> {
        if self.parser.depth > 0 {
            self.parser.count_steps(NESTED_IMAGE_CHECK_STEPS)?;
        }
        let start = self.parser.source().read_counter();
        let token = self.nested(Self::parse_next_token);
        self.unread_to(start)?;
        match token {
            Ok(token) => Ok(token
                .as_ref()
                .and_then(ContentToken::operator)
                .is_none_or(is_known_operator)),
            Err(error) if error.is_io() => Ok(false),
            Err(error) => Err(error),
        }
    }
}

fn name_of(token: &Option<ContentToken>) -> Option<Name> {
    match token {
        Some(ContentToken::Object(object)) => object.as_name().cloned(),
        _ => None,
    }
}

/// `getInlineImageKey(..., Length)`: the short key wins.
fn inline_image_length(parameters: &CosDictionary) -> CosObject {
    let key = if parameters.known_key("L") {
        "L"
    } else {
        "Length"
    };
    parameters.key(key)
}
