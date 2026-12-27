// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/parser/SignatureParser.java

use super::base_parser::is_eol;
use super::cos_parser::CosParser;
use crate::cos::{CosKey, CosObject, CosType};
use crate::document::Document;
use crate::source::SeekableInput;
use crate::stream::{ByteStream, ParserStream};
use crate::{Error, Result};

const EOF_MARKER: &[u8; 5] = b"%%EOF";
/// `Contents n g R` that leads to another reference.
const MAX_REFERENCES: usize = 256;

/// The byte range a signature should have, computed from its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignatureByteRange {
    pub byte_range: [i64; 4],
    /// `getFloatingBytesNumberForLastByteRangeObtained()`: length of the EOL
    /// behind `%%EOF`, which may be left out of the signature.
    pub floating_bytes: i64,
    /// Nothing follows the `%%EOF` the range ends with.
    pub is_stream_end: bool,
}

/// `getByteRangeBySignatureOffset(long)`: `signature_offset` is the offset of
/// the signature dictionary's object as the xref states it.
pub fn signature_byte_range(
    document: &Document,
    signature_offset: i64,
) -> Result<SignatureByteRange> {
    let source = SeekableInput::new(document.source().clone());
    let mut parser = SignatureParser {
        parser: CosParser::new(source, document.budget()),
        document,
        contents: (0, 0),
        floating_bytes: 0,
        is_stream_end: true,
    };
    parser.byte_range(signature_offset)
}

struct SignatureParser<'d> {
    parser: CosParser<'static, SeekableInput>,
    document: &'d Document,
    /// Start and end of the value of `Contents`.
    contents: (i64, i64),
    floating_bytes: i64,
    is_stream_end: bool,
}

impl SignatureParser<'_> {
    fn input(&mut self) -> &mut SeekableInput {
        self.parser.source_mut()
    }

    fn byte_range(&mut self, signature_offset: i64) -> Result<SignatureByteRange> {
        self.input().seek(signature_offset)?;
        self.skip_id()?;
        self.dictionary()?;
        let (start, end) = self.contents;
        let next_xref = self
            .document
            .start_xrefs()
            .find(|&offset| offset > end)
            .unwrap_or(end);
        let eof = self.offset_of_next_eof(next_xref)?;
        Ok(SignatureByteRange {
            byte_range: [0, start, end, eof - end],
            floating_bytes: self.floating_bytes,
            is_stream_end: self.is_stream_end,
        })
    }

    /// Looks for the key `Contents`.
    fn dictionary(&mut self) -> Result<()> {
        self.parser.base.skip_spaces(false)?;
        self.parser.base.skip_expected_character(b'<')?;
        self.parser.base.skip_expected_character(b'<')?;
        loop {
            self.parser.base.skip_spaces(false)?;
            let before = self.input().offset();
            if self.input().peek()? == Some(b'>') {
                return Ok(());
            }
            match self.parser.name()? {
                Some(key) if key == "Contents" => return self.contents_value(0),
                Some(_) => self.skip_value()?,
                None if self.input().is_eof() && self.input().offset() == before => {
                    // Java looks for the next name here forever
                    return Err(Error::Limit("signature dictionary without an end"));
                }
                None => {}
            }
        }
    }

    /// `passCOSDictionaryValue()`
    fn skip_value(&mut self) -> Result<()> {
        let offset = self.input().offset();
        let number = self.parser.next_object()?;
        self.parser.base.skip_spaces(false)?;
        if !self.parser.base.is_digit()? {
            return Ok(());
        }
        let generation = self.parser.next_object()?;
        self.parser.base.skip_spaces(false)?;
        self.parser.base.skip_expected_character(b'R')?;
        self.check_integer(&number, offset)?;
        self.check_integer(&generation, offset)
    }

    fn check_integer(&self, object: &CosObject, offset: i64) -> Result<()> {
        if object.cos_type() == CosType::Integer {
            return Ok(());
        }
        Err(self.error(
            &format!("expected number but got {:?}", object.cos_type()),
            offset,
        ))
    }

    fn error(&self, message: &str, offset: i64) -> Error {
        Error::Io(format!("{message}(offset = {offset})"))
    }

    /// `parseSignatureValue()`
    fn contents_value(&mut self, references: usize) -> Result<()> {
        if references > MAX_REFERENCES {
            return Err(Error::Limit("references to signature contents"));
        }
        self.parser.base.skip_spaces(false)?;
        let start = self.input().offset();
        let number = self.parser.next_object()?;
        let end = self.input().offset();
        self.parser.base.skip_spaces(false)?;
        if !self.parser.base.is_digit()? {
            self.contents = (start, end);
            return Ok(());
        }
        let generation_offset = self.input().offset();
        let generation = self.parser.next_object()?;
        self.parser.base.skip_spaces(false)?;
        let byte = self.input().read_byte()?;
        if byte == Some(b'R') {
            self.check_integer(&number, start)?;
            self.check_integer(&generation, generation_offset)?;
            let key = CosKey::new(
                number.integer().unwrap_or(0) as i32,
                generation.integer().unwrap_or(0) as i32,
            );
            let offset = self
                .document
                .offset(key)
                .wrapping_add(self.document.header().header_offset());
            self.input().seek(offset)?;
            self.contents_value(references + 1)?;
        }
        if byte != Some(b'o') {
            let found = byte.map_or('\u{FFFF}', char::from);
            let offset = self.input().current_offset();
            return Err(self.error(
                &format!("\"R\" or \"obj\" expected, but '{found}' found"),
                offset,
            ));
        }
        self.parser.base.skip_expected_character(b'b')?;
        self.parser.base.skip_expected_character(b'j')?;
        self.parser.base.skip_spaces(false)?;
        let start = self.input().offset();
        self.parser.next_object()?;
        self.contents = (start, self.input().offset());
        Ok(())
    }

    /// Offset behind the next `%%EOF` outside of a stream and the EOL after it.
    fn offset_of_next_eof(&mut self, offset: i64) -> Result<i64> {
        let start = offset.wrapping_add(self.document.header().header_offset());
        let mut buffer = *EOF_MARKER;
        buffer.fill(0);
        self.input().seek(start)?;
        self.input().read_buffer(&mut buffer)?;
        self.input().unread(buffer.len() - 1)?;
        let mut is_stream = false;
        while is_stream || !self.is_eof_marker(&buffer)? {
            let keyword: &[u8] = if is_stream { b"endstream" } else { b"stream" };
            let mut word = vec![0; keyword.len()];
            let read = self.input().read_buffer(&mut word)?;
            let mut unread = 0;
            if word == keyword {
                is_stream = !is_stream;
                buffer.copy_from_slice(&word[..EOF_MARKER.len()]);
            } else {
                match read {
                    Some(read) => self.input().unread(read)?,
                    None => self.input().seek_from_current_position(1)?,
                }
                self.input().read_buffer(&mut buffer)?;
                unread = buffer.len() - 1;
            }
            if self.input().is_eof() {
                self.input().seek(start)?;
                return Ok(self.input().stream_length());
            }
            self.input().unread(unread)?;
        }
        let mut result = self.input().offset() - 1 + EOF_MARKER.len() as i64;
        self.input().skip(EOF_MARKER.len() - 1)?;
        self.floating_bytes = 0;
        let mut next = self.input().read_byte()?;
        if let Some(byte) = next.filter(|&byte| is_eol(byte)) {
            self.floating_bytes = 1;
            next = if byte == b'\n' {
                self.input().peek()?
            } else {
                self.input().read_byte()?
            };
            if byte == b'\r' && next == Some(b'\n') {
                self.floating_bytes = 2;
                next = self.input().peek()?;
            }
        }
        result += self.floating_bytes;
        self.is_stream_end = next.is_none();
        self.input().seek(start)?;
        Ok(result)
    }

    /// `isEOFFound`: only spaces may stand between the EOL and the marker.
    fn is_eof_marker(&mut self, buffer: &[u8]) -> Result<bool> {
        if buffer != EOF_MARKER {
            return Ok(false);
        }
        let position = self.input().offset();
        self.input().unread(2)?;
        let mut byte = self.input().peek()?;
        while !byte.is_some_and(is_eol) {
            self.input().unread(1)?;
            byte = self.input().peek()?;
            // an EOL behind the spaces is refused as well
            if byte != Some(b' ') {
                self.input().seek(position)?;
                return Ok(false);
            }
        }
        self.input().seek(position)?;
        Ok(true)
    }

    /// Skips the number in front of `g obj` or the whole key.
    fn skip_id(&mut self) -> Result<()> {
        self.parser.next_object()?;
        self.parser.queues.objects.clear();
        self.parser.queues.flag = true;
        Ok(())
    }
}
