// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>

use std::sync::Arc;

use super::content_stream::ContentToken;
use crate::Result;
use crate::cos::{CosArray, CosDictionary, CosObject, CosString, CosValue, Name};
use crate::limits::{Budget, Memory};

/// A token is never split between two chunks.
const CHUNK_BYTES: usize = 1 << 16;
const MIN_CHUNK_BYTES: usize = 64;
/// Estimated bytes of an object that is not encoded, without its content.
const OBJECT_BYTES: usize = 200;

// A byte below is the integer itself.
const MAX_SMALL_INTEGER: i64 = 199;
const EMPTY: u8 = 200;
const NULL: u8 = 201;
const FALSE: u8 = 202;
const TRUE: u8 = 203;
const INTEGER_16: u8 = 204;
const INTEGER_32: u8 = 205;
const INTEGER_64: u8 = 206;
const REAL: u8 = 207;
/// `DECIMAL_16 + n` is an `i16` divided by 10^(n + 1).
const DECIMAL_16: u8 = 208;
/// `DECIMAL_32 + n` is an `i32` divided by 10^(n + 1).
const DECIMAL_32: u8 = 214;
const STRING: u8 = 220;
const HEX_STRING: u8 = 221;
const NAME: u8 = 222;
const ARRAY: u8 = 223;
const DICTIONARY: u8 = 224;
/// An index into `objects`.
const OBJECT: u8 = 225;
const OPERATOR: u8 = 226;
/// `SHORT_OPERATOR + n` is the name of an operator with n bytes.
const SHORT_OPERATOR: u8 = 227;
const MAX_SHORT_OPERATOR: usize = 3;

const POWERS_OF_TEN: [f64; 6] = [1e1, 1e2, 1e3, 1e4, 1e5, 1e6];

/// The operators and operands of a content stream, encoded in about as many
/// bytes as the content has.
pub struct ContentTokens {
    chunks: Vec<Vec<u8>>,
    /// Operands without an encoding, such as references.
    objects: Vec<CosObject>,
    token: Vec<u8>,
    memory: Memory,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TokenPosition {
    chunk: usize,
    offset: usize,
}

/// An operator and the position of its operands.
#[derive(Debug, Clone, Copy)]
pub struct Instruction<'a> {
    pub operator: &'a str,
    operands: TokenPosition,
    operand_count: usize,
}

impl ContentTokens {
    pub fn new(budget: &Arc<Budget>) -> Self {
        ContentTokens {
            chunks: Vec::new(),
            objects: Vec::new(),
            token: Vec::new(),
            memory: Memory::new(budget),
        }
    }

    /// For what the owner keeps together with the tokens.
    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    /// The parameters of an inline image become the last operand of `BI`. The
    /// data of the image is dropped.
    pub fn push(&mut self, token: &ContentToken) -> Result<()> {
        match token {
            ContentToken::Object(object) => self.push_object(object),
            ContentToken::Operator(operator) => self.push_operator(operator.name()),
            ContentToken::BeginImage(image) => {
                let parameters = image.parameters.clone().map(CosObject::from);
                self.push_object(&parameters.unwrap_or_default())?;
                self.push_operator("BI")
            }
            ContentToken::ImageData(_) => self.push_operator("ID"),
        }
    }

    fn push_object(&mut self, object: &CosObject) -> Result<()> {
        self.token.clear();
        let known_objects = self.objects.len();
        encode(object, &mut self.token, &mut self.objects);
        let added = self.objects.get(known_objects..).unwrap_or_default();
        self.memory.add(added.iter().map(estimated_bytes).sum())?;
        self.push_token()
    }

    fn push_operator(&mut self, name: &str) -> Result<()> {
        self.token.clear();
        if name.len() <= MAX_SHORT_OPERATOR {
            self.token.push(SHORT_OPERATOR + name.len() as u8);
        } else {
            self.token.push(OPERATOR);
            encode_length(name.len(), &mut self.token);
        }
        self.token.extend_from_slice(name.as_bytes());
        self.push_token()
    }

    fn push_token(&mut self) -> Result<()> {
        let is_full = |chunk: &Vec<u8>| chunk.len() + self.token.len() > CHUNK_BYTES;
        if self.chunks.last().is_none_or(is_full) {
            self.chunks.push(Vec::new());
        }
        let Some(chunk) = self.chunks.last_mut() else {
            return Ok(());
        };
        let length = chunk.len() + self.token.len();
        if length > chunk.capacity() {
            let capacity = (2 * chunk.capacity()).clamp(MIN_CHUNK_BYTES, CHUNK_BYTES);
            let capacity = capacity.max(length);
            self.memory.add(capacity - chunk.capacity())?;
            chunk.reserve_exact(capacity - chunk.len());
        }
        chunk.extend_from_slice(&self.token);
        Ok(())
    }

    /// The operator at `position` or behind it. Moves `position` behind the
    /// operator. Operands without an operator at the end are ignored.
    pub fn next_instruction(&self, position: &mut TokenPosition) -> Option<Instruction<'_>> {
        let operands = *position;
        let mut operand_count = 0;
        loop {
            let mut reader = self.reader(position)?;
            let before = reader.0.len();
            let operator = reader.operator();
            if operator.is_none() {
                reader.skip_object()?;
                operand_count += 1;
            }
            position.offset += before - reader.0.len();
            if let Some(operator) = operator {
                return Some(Instruction {
                    operator,
                    operands,
                    operand_count,
                });
            }
        }
    }

    pub fn operands(&self, instruction: &Instruction) -> Vec<CosObject> {
        let mut position = instruction.operands;
        let mut operands = Vec::with_capacity(instruction.operand_count);
        while operands.len() < instruction.operand_count {
            let Some(mut reader) = self.reader(&mut position) else {
                break;
            };
            let before = reader.0.len();
            let Some(operand) = reader.object(&self.objects) else {
                break;
            };
            operands.push(operand);
            position.offset += before - reader.0.len();
        }
        operands
    }

    fn reader(&self, position: &mut TokenPosition) -> Option<Reader<'_>> {
        let mut chunk = self.chunks.get(position.chunk)?;
        if position.offset >= chunk.len() {
            position.chunk += 1;
            position.offset = 0;
            chunk = self.chunks.get(position.chunk)?;
        }
        chunk.get(position.offset..).map(Reader)
    }
}

fn encode(object: &CosObject, bytes: &mut Vec<u8>, objects: &mut Vec<CosObject>) {
    let is_plain = object.key.is_none() && object.spacing.is_none();
    match &object.value {
        CosValue::Empty if is_plain => bytes.push(EMPTY),
        CosValue::Null if is_plain => bytes.push(NULL),
        CosValue::Boolean(value) if is_plain => bytes.push(if *value { TRUE } else { FALSE }),
        CosValue::Integer(value) if is_plain => encode_integer(*value, bytes),
        CosValue::Real(value) if is_plain => encode_real(*value, bytes),
        CosValue::Name(name) if is_plain => {
            bytes.push(NAME);
            encode_bytes(name.as_bytes(), bytes);
        }
        CosValue::String(string) if is_plain => {
            let plain = CosString::default();
            let is_default = !string.is_hex
                && string.hex_count == plain.hex_count
                && string.contains_only_hex == plain.contains_only_hex;
            if is_default {
                bytes.push(STRING);
            } else {
                bytes.push(HEX_STRING);
                let flags = u8::from(string.is_hex) | u8::from(string.contains_only_hex) << 1;
                bytes.push(flags);
                bytes.extend(string.hex_count.to_le_bytes());
            }
            encode_bytes(&string.value, bytes);
        }
        CosValue::Array(array) if is_plain => {
            bytes.push(ARRAY);
            encode_nested(bytes, |bytes| {
                for item in array.items() {
                    encode(item, bytes, objects);
                }
            });
        }
        CosValue::Dictionary(dictionary)
            if is_plain && dictionary.entries.is_rebuilt_in_order() =>
        {
            bytes.push(DICTIONARY);
            encode_nested(bytes, |bytes| {
                for (key, value) in dictionary.iter() {
                    encode_bytes(key.as_bytes(), bytes);
                    encode(value, bytes, objects);
                }
            });
        }
        _ => {
            bytes.push(OBJECT);
            encode_length(objects.len(), bytes);
            objects.push(object.clone());
        }
    }
}

fn estimated_bytes(object: &CosObject) -> usize {
    let content = match &object.value {
        CosValue::Name(name) => name.as_bytes().len(),
        CosValue::String(string) => string.value.len(),
        CosValue::Array(array) => array.items().iter().map(estimated_bytes).sum(),
        CosValue::Dictionary(dictionary) => dictionary
            .iter()
            .map(|(key, value)| key.as_bytes().len() + estimated_bytes(value))
            .sum(),
        _ => 0,
    };
    OBJECT_BYTES + content
}

fn encode_integer(value: i64, bytes: &mut Vec<u8>) {
    if (0..=MAX_SMALL_INTEGER).contains(&value) {
        bytes.push(value as u8);
    } else if let Ok(value) = i16::try_from(value) {
        bytes.push(INTEGER_16);
        bytes.extend(value.to_le_bytes());
    } else if let Ok(value) = i32::try_from(value) {
        bytes.push(INTEGER_32);
        bytes.extend(value.to_le_bytes());
    } else {
        bytes.push(INTEGER_64);
        bytes.extend(value.to_le_bytes());
    }
}

/// Numbers with few decimals are integers divided by a power of ten. Dividing
/// rounds like reading the decimal number.
fn encode_real(value: f64, bytes: &mut Vec<u8>) {
    for (index, power) in (0u8..).zip(POWERS_OF_TEN) {
        // saturates for large numbers, which then differ
        let scaled = (value * power).round() as i32;
        if (f64::from(scaled) / power).to_bits() != value.to_bits() {
            continue;
        }
        if let Ok(scaled) = i16::try_from(scaled) {
            bytes.push(DECIMAL_16 + index);
            bytes.extend(scaled.to_le_bytes());
        } else {
            bytes.push(DECIMAL_32 + index);
            bytes.extend(scaled.to_le_bytes());
        }
        return;
    }
    bytes.push(REAL);
    bytes.extend(value.to_le_bytes());
}

/// Seven bits for each byte, the lowest first.
fn encode_length(length: usize, bytes: &mut Vec<u8>) {
    let mut rest = length;
    while rest >= 0x80 {
        bytes.push(rest as u8 | 0x80);
        rest >>= 7;
    }
    bytes.push(rest as u8);
}

fn encode_bytes(value: &[u8], bytes: &mut Vec<u8>) {
    encode_length(value.len(), bytes);
    bytes.extend_from_slice(value);
}

/// Items with their length in bytes in front.
fn encode_nested(bytes: &mut Vec<u8>, encode_items: impl FnOnce(&mut Vec<u8>)) {
    let start = bytes.len();
    bytes.extend([0; 4]);
    encode_items(bytes);
    let length = u32::try_from(bytes.len() - start - 4).unwrap_or(u32::MAX);
    if let Some(field) = bytes.get_mut(start..start + 4) {
        field.copy_from_slice(&length.to_le_bytes());
    }
}

/// The bytes from a token on. The methods return `None` for bytes that
/// [`encode`] does not write.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        let (byte, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*byte)
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn length(&mut self) -> Option<usize> {
        let mut length = 0;
        for shift in (0..usize::BITS).step_by(7) {
            let byte = self.byte()?;
            length |= usize::from(byte & 0x7F) << shift;
            if byte < 0x80 {
                return Some(length);
            }
        }
        None
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let length = self.length()?;
        self.take(length)
    }

    fn nested(&mut self) -> Option<Reader<'a>> {
        let length = u32::from_le_bytes(self.array()?);
        self.take(length as usize).map(Reader)
    }

    /// Reads nothing if the next token is an operand.
    fn operator(&mut self) -> Option<&'a str> {
        let tag = *self.0.first()?;
        if tag < OPERATOR {
            return None;
        }
        self.byte()?;
        let name = match tag {
            OPERATOR => self.bytes()?,
            _ => self.take(usize::from(tag - SHORT_OPERATOR))?,
        };
        std::str::from_utf8(name).ok()
    }

    fn skip_object(&mut self) -> Option<()> {
        let tag = self.byte()?;
        let length = match tag {
            INTEGER_16 | DECIMAL_16..DECIMAL_32 => 2,
            INTEGER_32 | DECIMAL_32..STRING => 4,
            INTEGER_64 | REAL => 8,
            STRING | NAME => self.length()?,
            HEX_STRING => {
                self.take(9)?;
                self.length()?
            }
            ARRAY | DICTIONARY => return self.nested().map(|_| ()),
            OBJECT => return self.length().map(|_| ()),
            _ => 0,
        };
        self.take(length).map(|_| ())
    }

    fn object(&mut self, objects: &[CosObject]) -> Option<CosObject> {
        let tag = self.byte()?;
        Some(match tag {
            EMPTY => CosObject::empty(),
            NULL => CosObject::null(),
            FALSE => false.into(),
            TRUE => true.into(),
            INTEGER_16 => i64::from(i16::from_le_bytes(self.array()?)).into(),
            INTEGER_32 => i64::from(i32::from_le_bytes(self.array()?)).into(),
            INTEGER_64 => i64::from_le_bytes(self.array()?).into(),
            REAL => f64::from_le_bytes(self.array()?).into(),
            DECIMAL_16..DECIMAL_32 => {
                let power = POWERS_OF_TEN.get(usize::from(tag - DECIMAL_16))?;
                (f64::from(i16::from_le_bytes(self.array()?)) / power).into()
            }
            DECIMAL_32..STRING => {
                let power = POWERS_OF_TEN.get(usize::from(tag - DECIMAL_32))?;
                (f64::from(i32::from_le_bytes(self.array()?)) / power).into()
            }
            STRING => CosString::new(self.bytes()?, false).into(),
            HEX_STRING => {
                let flags = self.byte()?;
                let hex_count = i64::from_le_bytes(self.array()?);
                CosString {
                    value: self.bytes()?.to_vec(),
                    is_hex: flags & 1 != 0,
                    hex_count,
                    contains_only_hex: flags & 2 != 0,
                }
                .into()
            }
            NAME => Name::new(self.bytes()?).into(),
            ARRAY => {
                let mut nested = self.nested()?;
                let mut items = Vec::new();
                while !nested.0.is_empty() {
                    items.push(nested.object(objects)?);
                }
                CosArray::new(items).into()
            }
            DICTIONARY => {
                let mut nested = self.nested()?;
                let mut dictionary = CosDictionary::new();
                while !nested.0.is_empty() {
                    let key = Name::new(nested.bytes()?);
                    dictionary.entries.insert(key, nested.object(objects)?);
                }
                dictionary.into()
            }
            OBJECT => objects.get(self.length()?)?.clone(),
            _ if tag < EMPTY => i64::from(tag).into(),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Limits;
    use crate::parser::PdfStreamParser;
    use crate::source::{ByteSource, SeekableInput, SourceKind};

    fn parsed_tokens(content: &[u8]) -> Vec<ContentToken> {
        let source = ByteSource::new(content.to_vec().into(), SourceKind::Memory);
        let input = Box::new(SeekableInput::new(source));
        let mut tokens = Vec::new();
        let mut parser = PdfStreamParser::new(input, &Arc::default()).unwrap();
        parser.parse_tokens(&mut tokens).unwrap();
        tokens
    }

    fn encoded(tokens: &[ContentToken]) -> ContentTokens {
        let mut result = ContentTokens::new(&Arc::default());
        for token in tokens {
            result.push(token).unwrap();
        }
        result
    }

    fn instructions(tokens: &ContentTokens) -> Vec<(String, Vec<CosObject>)> {
        let mut position = TokenPosition::default();
        std::iter::from_fn(|| tokens.next_instruction(&mut position))
            .map(|instruction| (instruction.operator.into(), tokens.operands(&instruction)))
            .collect()
    }

    #[test]
    fn operands_are_the_same_after_encoding() {
        let content: &[u8] = b"q 0 199 200 -1 32767 -32768 32768 2147483647 -2147483648 \
            2147483648 9223372036854775807 cm 0.1 -0.5 .25 -0.0 1.005 3.14159 1234.567 99999.99 \
            0.0000001 123456789012.5 1e5 c /N /A#20B /a#ff (a\\)\xe4) () <41 4> <4x> null true false \
            [ [1 2.5] () [] /X null 4 0 R ] TJ \
            /P <</MCID 7 /Lang (de) /A <</B [1]>> /C 4 0 R>> BDC \
            <</A 1/B 2/C 3/D 4/E 5/F 6/G 7/H 8/I 9/J 10/K 11/L 12/M 13/N 14>> DP \
            verylongoperator \x80 T* 1 2";
        let tokens = parsed_tokens(content);
        let mut operands: Vec<&CosObject> = Vec::new();
        let mut expected = Vec::new();
        for token in &tokens {
            match token {
                ContentToken::Object(object) => operands.push(object),
                ContentToken::Operator(operator) => {
                    let operands = std::mem::take(&mut operands);
                    expected.push(format!("{} {operands:?}", operator.name()));
                }
                _ => panic!("inline image"),
            }
        }
        let actual: Vec<String> = instructions(&encoded(&tokens))
            .iter()
            .map(|(operator, operands)| format!("{operator} {operands:?}"))
            .collect();
        assert_eq!(actual, expected);
        assert_eq!(operands.len(), 2);
    }

    #[test]
    fn parameters_are_the_last_operand_of_an_inline_image() {
        let tokens = encoded(&parsed_tokens(b"3 BI /W 1 /H 2 ID abc EI Q"));
        let instructions = instructions(&tokens);
        let names: Vec<&str> = instructions.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["BI", "Q"]);
        let operands = &instructions[0].1;
        assert_eq!(operands.len(), 2);
        assert_eq!(operands[1].integer_key("H"), Some(2));
    }

    #[test]
    fn tokens_continue_in_the_next_chunk() {
        let long = "x".repeat(CHUNK_BYTES);
        let content = format!("{}({long}) Tj 5 w", "1 2 m ".repeat(20_000));
        let instructions = instructions(&encoded(&parsed_tokens(content.as_bytes())));
        assert_eq!(instructions.len(), 20_002);
        assert!(instructions[..20_000].iter().all(|(name, operands)| {
            name == "m" && operands.len() == 2 && operands[1].integer() == Some(2)
        }));
        let text = instructions[20_000].1[0].as_string().unwrap();
        assert_eq!(text.as_bytes(), long.as_bytes());
        assert_eq!(instructions[20_001].1[0].integer(), Some(5));
    }

    #[test]
    fn memory_is_in_proportion_to_the_content() {
        let content = "12.5 700.25 m 1 0 0 rg 13 99.99 l S\n".repeat(20_000);
        let tokens = parsed_tokens(content.as_bytes());
        let limits = Limits {
            max_memory_bytes: content.len() as u64,
            ..Limits::default()
        };
        let mut encoded = ContentTokens::new(&Budget::new(limits));
        assert!(tokens.iter().all(|token| encoded.push(token).is_ok()));
    }
}
