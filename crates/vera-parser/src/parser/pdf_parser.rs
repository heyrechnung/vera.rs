// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/parser/PDFParser.java,
// org/verapdf/cos/COSHeader.java

use std::collections::HashSet;

use super::cos_parser::{CosParser, is_plain_dictionary};
use super::token::{Keyword, TokenType};
use super::xref::{FIRST_XREF_ENTRY, XrefEntry, XrefInfo, XrefSection, direct, parse_xref_stream};
use crate::cos::char_table::is_space;
use crate::cos::{CosKey, CosObject, CosTrailer, CosType, Name, ObjectSpacing};
use crate::source::SeekableInput;
use crate::stream::{ByteStream, ParserStream};
use crate::{Error, Result};

const LINEARIZATION_DICTIONARY_LOOKUP_SIZE: i64 = 1024;
const STARTXREF_KEYWORD_LOOKUP_SIZE: i64 = 1024;
const HEADER_PATTERN: &[u8] = b"%PDF-";
const DEFAULT_VERSION: f32 = 1.4;
const STARTXREF: &[u8; 9] = b"startxref";
const EOF_MARKER: &[u8; 5] = b"%%EOF";
const CAN_NOT_LOCATE_XREF_TABLE: &str = "can not locate xref table";

/// `COSHeader`
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CosHeader {
    pub(crate) header: Vec<u8>,
    pub(crate) header_offset: i64,
    pub(crate) version: f32,
    pub(crate) comment_bytes: [u8; 4],
}

impl CosHeader {
    /// `getHeader()`: the whole line, also what stands before `%PDF-`.
    pub fn header(&self) -> String {
        crate::java::decode_latin1(&self.header)
    }

    /// Where `%PDF-` starts. All offsets in the file count from here.
    pub fn header_offset(&self) -> i64 {
        self.header_offset
    }

    pub fn version(&self) -> f32 {
        self.version
    }

    /// `getHeaderCommentByte1()` to `4`: zeros without a valid comment in the
    /// second line.
    pub fn comment_bytes(&self) -> [u8; 4] {
        self.comment_bytes
    }
}

/// What `PDFParser` finds out about the file while it reads the xref.
#[derive(Debug)]
pub(crate) struct XrefScan {
    /// Oldest section first.
    pub infos: Vec<XrefInfo>,
    pub last_trailer_offset: i64,
    pub last_xref_stream: Option<CosObject>,
    pub contains_xref_stream: bool,
    /// `Encrypt` of the oldest section that has one.
    pub encryption: Option<CosObject>,
    pub xref_eol_markers_comply_pdfa: bool,
    pub subsection_header_space_separated: bool,
}

impl CosParser<'_, SeekableInput> {
    /// `parseHeader()`
    pub(crate) fn header(&mut self) -> Result<CosHeader> {
        self.source_mut().seek(0)?;
        let mut line = self.base.read_line()?.to_vec();
        if find(&line, HEADER_PATTERN).is_none() {
            loop {
                line = self.base.read_line()?.to_vec();
                if find(&line, &HEADER_PATTERN[1..]).is_some()
                    || line.first().is_some_and(u8::is_ascii_digit)
                {
                    break;
                }
            }
        }
        loop {
            self.source_mut().unread(1)?;
            if !self.base.is_next_byte_eol()? {
                break;
            }
        }
        self.source_mut().next_byte()?;

        let start = find(&line, HEADER_PATTERN);
        let header_offset =
            self.source().offset() - line.len() as i64 + start.map_or(-1, |start| start as i64);
        self.base.skip_single_eol()?;
        let version = header_version(&line[start.unwrap_or(0)..]);
        let comment_bytes = match self.base.read_line()? {
            &[b'%', first, second, third, fourth, ..] => [first, second, third, fourth],
            _ => [0; 4],
        };
        self.source_mut().seek(0)?;
        Ok(CosHeader {
            header: line,
            header_offset,
            version,
            comment_bytes,
        })
    }

    /// `isLinearized()`
    pub(crate) fn is_linearized(&mut self) -> Result<bool> {
        match self.check_linearization_dictionary() {
            Err(error) if error.is_io() => Ok(false),
            result => result,
        }
    }

    fn check_linearization_dictionary(&mut self) -> Result<bool> {
        self.source_mut().seek(0)?;
        if !self
            .base
            .find_keyword_within(Keyword::Obj, LINEARIZATION_DICTIONARY_LOOKUP_SIZE)?
        {
            return Ok(false);
        }
        // goes back over `n 0 obj`, and further while the number is longer
        self.source_mut().unread(7)?;
        self.source_mut().unread(1)?;
        while !self.source_mut().read_byte()?.is_some_and(is_space) {
            self.source_mut().unread(2)?;
        }
        let offset = self.source().offset();
        let object = self.object_at(offset)?;
        let dictionary = self.resolved(object)?;
        if dictionary.cos_type() != CosType::Dictionary
            || dictionary.known_key("Linearized") != Some(true)
        {
            return Ok(false);
        }
        let length = dictionary.key("L").unwrap_or_default();
        let length = self
            .resolved(length)?
            .integer()
            .ok_or_else(|| Error::runtime("Linearization dictionary without L"))?;
        Ok(length != 0
            && length == self.source().stream_length()
            && self.source().offset() < LINEARIZATION_DICTIONARY_LOOKUP_SIZE)
    }

    fn resolved(&mut self, object: CosObject) -> Result<CosObject> {
        if !object.is_indirect() {
            return Ok(object);
        }
        self.with_document(|document, context| document.direct(&object, context))
            .unwrap_or_else(|| Ok(CosObject::empty()))
    }

    /// `calculatePostEOFDataSize()`: the result is cut to a byte, -1 stands for
    /// a missing marker.
    pub(crate) fn post_eof_data_size(&mut self) -> Result<i8> {
        let lookup_size = self.source().stream_length().min(1024);
        self.source_mut().seek_from_end(lookup_size)?;
        let mut buffer = vec![0; lookup_size as usize];
        self.source_mut().read(&mut buffer)?;

        let mut matched = 0;
        for (index, &byte) in buffer.iter().enumerate().rev() {
            if byte != EOF_MARKER[EOF_MARKER.len() - 1 - matched] {
                // the current byte is not compared again
                matched = 0;
                continue;
            }
            matched += 1;
            if matched < EOF_MARKER.len() {
                continue;
            }
            let after = &buffer[index + EOF_MARKER.len()..];
            let size = after.len() as i8;
            let eol_length = match after {
                _ if size <= 0 => 0,
                [b'\r', b'\n', ..] => 2,
                [b'\r' | b'\n', ..] => 1,
                _ => 0,
            };
            return Ok(size - eol_length);
        }
        Ok(-1)
    }

    /// `getObject(long)`: the object whose header `n g obj` follows at
    /// `offset`. Empty if there is no header, or if the xref does not know the
    /// key in it.
    pub(crate) fn object_at(&mut self, offset: i64) -> Result<CosObject> {
        self.clear();
        self.source_mut().seek(offset)?;

        self.base.skip_spaces(false)?;
        let start = self.source().offset();
        self.source_mut().seek(start - 1)?;
        let mut header = self.base.is_next_byte_eol()?;
        self.source_mut().skip(1)?;

        self.base.next_token()?;
        if self.token_type() != TokenType::Integer {
            return Ok(CosObject::empty());
        }
        let number = self.base.token.integer;
        let mut header_format = self.is_single_space()?;
        self.base.next_token()?;
        if self.token_type() != TokenType::Integer {
            return Ok(CosObject::empty());
        }
        let generation = self.base.token.integer;
        header_format &= self.is_single_space()?;
        self.base.next_token()?;
        // any other word is accepted, too
        if self.token_type() != TokenType::Keyword && self.base.token.keyword != Some(Keyword::Obj)
        {
            return Ok(CosObject::empty());
        }

        let key = CosKey::new(number as i32, generation as i32);
        self.queues.key_of_current_object = Some(key);
        if self
            .host
            .as_ref()
            .is_some_and(|host| host.document.is_unknown(key))
        {
            return Ok(CosObject::empty());
        }
        header &= self.base.is_next_byte_eol()?;

        let mut object = self.next_object()?;
        if object.as_stream().is_some() {
            object = self
                .with_document(|document, context| document.decrypt_stream(key, object, context))
                .unwrap_or_else(|| Ok(CosObject::empty()))?;
        }

        let before = self.source().offset();
        self.base.skip_spaces(false)?;
        if self.source().offset() != before {
            self.source_mut().unread(1)?;
        }
        let mut end = self.base.is_next_byte_eol()?;
        let before_endobj = self.source().offset();
        if std::mem::replace(&mut self.queues.flag, true) {
            self.base.next_token()?;
        }
        if self.token_type() != TokenType::Keyword
            && self.base.token.keyword != Some(Keyword::EndObj)
        {
            self.source_mut().seek(before_endobj)?;
        }
        end &= self.base.is_next_byte_eol()?;
        Ok(object.with_spacing(ObjectSpacing {
            header,
            header_format,
            end,
        }))
    }

    /// Reads one byte. True if it is whitespace and the next one is not.
    fn is_single_space(&mut self) -> Result<bool> {
        let input = self.source_mut();
        Ok(input.read_byte()?.is_some_and(is_space) && !input.peek()?.is_some_and(is_space))
    }

    /// `findLastXRef()`
    fn find_last_xref(&mut self) -> Result<i64> {
        let keyword_length = STARTXREF.len() as i64;
        self.source_mut().seek_from_end(keyword_length)?;
        let mut buffer = [0; STARTXREF.len()];
        while self.source().stream_length() - self.source().offset() < STARTXREF_KEYWORD_LOOKUP_SIZE
        {
            self.source_mut().read_buffer(&mut buffer)?;
            if &buffer == STARTXREF {
                self.base.next_token()?;
                // without a number this is the last one read before
                return Ok(self.base.token.integer);
            }
            if self.source().offset() <= keyword_length {
                return Err(Error::io("Document doesn't contain startxref keyword"));
            }
            self.source_mut()
                .seek_from_current_position(-keyword_length - 1)?;
        }
        Err(Error::io(format!(
            "Document doesn't contain startxref keyword in the last \
             {STARTXREF_KEYWORD_LOOKUP_SIZE} bytes"
        )))
    }

    /// `getXRefInfo`: the newest section, its `XRefStm`, then `Prev` and so on.
    pub(crate) fn xref_infos(&mut self, offset_shift: i64, max_entries: usize) -> Result<XrefScan> {
        let mut scan = XrefScan {
            infos: Vec::new(),
            last_trailer_offset: 0,
            last_xref_stream: None,
            contains_xref_stream: false,
            encryption: None,
            xref_eol_markers_comply_pdfa: true,
            subsection_header_space_separated: true,
        };
        let mut offset = Some(self.find_last_xref()?);
        let mut prev_offsets = Vec::new();
        let mut processed = HashSet::new();
        let mut entries = 0;
        loop {
            let current = match offset.take() {
                Some(current) if processed.contains(&current) => continue,
                Some(current) => current,
                None => match prev_offsets.pop() {
                    Some(prev) if processed.contains(&prev) => {
                        return Err(Error::Runtime(self.error_message("XRef loop")));
                    }
                    Some(prev) => prev,
                    None => break,
                },
            };
            processed.insert(current);
            self.clear();
            let start_xref =
                self.find_actual_xref_offset(current.wrapping_add(offset_shift.max(0)))?;
            let mut info = XrefInfo {
                start_xref,
                section: XrefSection::new(max_entries),
                trailer: CosTrailer::default(),
            };
            self.xref_section_and_trailer(&mut info, &mut scan)?;
            entries += info.section.len();
            if entries > max_entries {
                return Err(Error::Limit("xref entries"));
            }
            prev_offsets.extend(info.trailer.prev()?);
            offset = direct(info.trailer.object().key("XRefStm").unwrap_or_default())?.integer();
            scan.infos.push(info);
        }
        scan.infos.reverse();
        Ok(scan)
    }

    /// Accepts `xref` or a number at `offset` or one byte before it.
    fn find_actual_xref_offset(&mut self, offset: i64) -> Result<i64> {
        let last = offset.saturating_sub(1).max(0);
        for current in (last..=offset.max(0)).rev() {
            self.source_mut().seek(current)?;
            self.base.next_token()?;
            if self.base.token.is_keyword(Keyword::Xref) || self.token_type() == TokenType::Integer
            {
                return Ok(current);
            }
        }
        Err(Error::io(CAN_NOT_LOCATE_XREF_TABLE))
    }

    fn xref_section_and_trailer(&mut self, info: &mut XrefInfo, scan: &mut XrefScan) -> Result<()> {
        let is_last_trailer = scan.last_trailer_offset == 0;
        if is_last_trailer {
            scan.last_trailer_offset = info.start_xref;
        }
        if self.token_type() != TokenType::Integer {
            self.xref_table(&mut info.section, scan)?;
            info.trailer = self.trailer()?;
        } else {
            let object = self.xref_stream()?;
            scan.contains_xref_stream = true;
            if is_last_trailer {
                scan.last_xref_stream = Some(object.clone());
            }
            if let Some(stream) = object.as_stream() {
                for key in ["Filter", "DecodeParms"] {
                    direct(stream.dictionary().key(key))?;
                }
                parse_xref_stream(stream, info)?;
            }
        }
        if info.trailer.object().known_key("Encrypt") == Some(true) {
            scan.encryption = info.trailer.encrypt();
        }
        Ok(())
    }

    /// `parseXrefTable`
    fn xref_table(&mut self, section: &mut XrefSection, scan: &mut XrefScan) -> Result<()> {
        let byte = self.source_mut().next_byte()?;
        if byte == b'\r' && self.source_mut().peek()? == Some(b'\n') {
            self.source_mut().next_byte()?;
        }
        if !matches!(byte, b'\r' | b'\n') || !self.base.is_digit()? {
            scan.xref_eol_markers_comply_pdfa = false;
        }
        self.base.next_token()?;

        while self.token_type() == TokenType::Integer {
            if self.source_mut().next_byte()? != b' ' || !self.base.is_digit()? {
                scan.subsection_header_space_separated = false;
            }
            let mut number = self.base.token.integer as i32;
            self.base.next_token()?;
            let count = self.base.token.integer as i32;
            for index in 0..count {
                self.base.next_token()?;
                let offset = self.base.token.integer;
                self.base.next_token()?;
                let generation = self.base.token.integer as i32;
                self.base.next_token()?;
                let Some(&kind) = self.base.token.value.first() else {
                    return Err(self.error("Failed to parse xref table"));
                };
                let entry = XrefEntry {
                    offset,
                    generation,
                    kind,
                };
                if index == 0 && entry == FIRST_XREF_ENTRY {
                    number = 0;
                }
                section.add_entry(number.wrapping_add(index), entry)?;
                self.skip_xref_entry_end()?;
            }
            self.base.next_token()?;
        }
        // back in front of the keyword `trailer`
        self.source_mut().seek_from_current_position(-7)
    }

    /// `checkXrefTableEntryLastBytes()`: an entry ends with CRLF, space and LF,
    /// or space and CR.
    fn skip_xref_entry_end(&mut self) -> Result<()> {
        let input = self.source_mut();
        let is_correct = match input.next_byte()? {
            b'\r' => input.next_byte()? == b'\n',
            b' ' => matches!(input.next_byte()?, b'\r' | b'\n'),
            _ => false,
        };
        if !is_correct {
            input.unread(1)?;
        }
        Ok(())
    }

    /// The first part of `parseXrefStream`, up to the check of the type.
    fn xref_stream(&mut self) -> Result<CosObject> {
        self.base.next_token()?;
        if self.token_type() != TokenType::Integer {
            return Err(Error::io(CAN_NOT_LOCATE_XREF_TABLE));
        }
        self.base.next_token()?;
        if !self.base.token.is_keyword(Keyword::Obj) {
            return Err(Error::io(CAN_NOT_LOCATE_XREF_TABLE));
        }
        let object = self.dictionary().map_err(|error| match error {
            Error::Limit(_) => error,
            _ => self.error("Exception during parsing xref stream"),
        })?;
        let is_xref = object.as_stream().is_some_and(|stream| {
            stream.dictionary().key("Type").as_name() == Some(&Name::from("XRef"))
        });
        if !is_xref {
            return Err(Error::io(CAN_NOT_LOCATE_XREF_TABLE));
        }
        Ok(object)
    }

    /// `getTrailer`: empty if there is no keyword `trailer` up to the end.
    fn trailer(&mut self) -> Result<CosTrailer> {
        if !self.base.find_keyword(Keyword::Trailer)? {
            return Ok(CosTrailer::default());
        }
        let object = direct(self.next_object()?)?;
        if !is_plain_dictionary(&object) {
            return Err(self.error("Trailer is empty or has invalid type"));
        }
        Ok(CosTrailer::new(object))
    }
}

fn find(line: &[u8], pattern: &[u8]) -> Option<usize> {
    line.windows(pattern.len())
        .position(|window| window == pattern)
}

/// The version from a header line that starts with `%PDF-`, if it contains that
/// at all. Everything behind three characters is ignored.
fn header_version(line: &[u8]) -> f32 {
    let line = if line.starts_with(HEADER_PATTERN) {
        &line[..line.len().min(HEADER_PATTERN.len() + 3)]
    } else {
        line
    };
    if line.starts_with(HEADER_PATTERN) && line.len() < HEADER_PATTERN.len() + 3 {
        return DEFAULT_VERSION;
    }
    let mut parts: Vec<&[u8]> = line.split(|&byte| byte == b'-').collect();
    while parts.last().is_some_and(|part| part.is_empty()) {
        parts.pop();
    }
    match parts[..] {
        [_, version] => parse_float(version).unwrap_or(DEFAULT_VERSION),
        _ => DEFAULT_VERSION,
    }
}

/// `Float.parseFloat` without hexadecimal notation.
fn parse_float(text: &[u8]) -> Option<f32> {
    let start = text.iter().position(|&byte| byte > b' ')?;
    let end = text.iter().rposition(|&byte| byte > b' ')?;
    let text = std::str::from_utf8(&text[start..=end]).ok()?;
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if matches!(unsigned, "NaN" | "Infinity") {
        return text.parse().ok();
    }
    let number = text.strip_suffix(['f', 'F', 'd', 'D']).unwrap_or(text);
    let is_decimal = number
        .bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-'));
    if is_decimal {
        number.parse().ok()
    } else {
        None
    }
}
