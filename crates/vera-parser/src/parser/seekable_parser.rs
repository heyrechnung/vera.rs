// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/parser/SeekableCOSParser.java

use super::base_parser::TokenSource;
use super::cos_parser::{CosParser, ObjectSource};
use super::token::Keyword;
use crate::cos::{CosDictionary, CosKey, CosObject, CosStream, FilterFlags};
use crate::source::{ByteSource, SeekableInput, SourceKind};
use crate::stream::{ByteStream, ParserStream};
use crate::{Error, Result};

const SEARCH_BUFFER_SIZE: usize = 512;

impl ObjectSource for SeekableInput {
    fn finish_dictionary(
        parser: &mut CosParser<'_, Self>,
        dictionary: CosDictionary,
    ) -> Result<CosObject> {
        let reset = parser.source().offset();
        parser.base.next_token()?;
        if parser.base.token.is_keyword(Keyword::Stream) {
            return parser.stream(dictionary);
        }
        parser.source_mut().seek(reset)?;
        Ok(dictionary.into())
    }

    fn object_error_message(&self, message: &str, key: Option<CosKey>) -> String {
        match key {
            Some(key) => {
                format!(
                    "{message}(object key = {key}, offset = {})",
                    self.current_offset()
                )
            }
            None => self.error_message(message),
        }
    }
}

impl CosParser<'_, SeekableInput> {
    /// `getStream(COSObject)`, called behind the keyword `stream`.
    fn stream(&mut self, dictionary: CosDictionary) -> Result<CosObject> {
        let stream_keyword_crlf_compliant = self.check_stream_spacings()?;
        let start = self.source().offset();
        if self.queues.stream_start_offsets.contains(&start) {
            return Err(Error::Runtime(self.error_message(
                "Incorrect type of Length value in stream dictionary",
            )));
        }
        self.queues.stream_start_offsets.push(start);
        let length = self.stream_length(&dictionary);
        self.queues.stream_start_offsets.pop();
        let length = length?;
        self.source_mut().seek(start)?;

        let source = match length {
            Some(length) if self.check_stream_length(length)? => self.random_access(length)?,
            _ => self.search_stream_end(start)?,
        };
        // Java registers the stream at the document, which is null
        if self.host.is_none() && source.kind() == SourceKind::File {
            return Err(Error::runtime("Stream without a document"));
        }
        let mut stream = CosStream::new(dictionary, source, FilterFlags::RawData);
        stream.stream_keyword_crlf_compliant = stream_keyword_crlf_compliant;
        self.check_endstream_spacings(&mut stream, start, length.unwrap_or(0))?;
        Ok(stream.into())
    }

    /// The value of `Length`. All errors but a reached limit count as a missing
    /// one.
    fn stream_length(&mut self, dictionary: &CosDictionary) -> Result<Option<i64>> {
        let length = dictionary.key("Length");
        if !length.is_indirect() {
            return Ok(length.integer());
        }
        match self.with_document(|document, context| document.direct(&length, context)) {
            Some(Err(error @ Error::Limit(_))) => Err(error),
            Some(Ok(length)) => Ok(length.integer()),
            Some(Err(_)) | None => Ok(None),
        }
    }

    /// `getRandomAccess(long)`
    fn random_access(&mut self, length: i64) -> Result<ByteSource> {
        let input = self.source_mut();
        let source = input.source().stream(input.offset(), length)?;
        input.seek_from_current_position(length)?;
        Ok(source)
    }

    /// Looks for `endstream` and stops in front of the EOL before it.
    fn search_stream_end(&mut self, start: i64) -> Result<ByteSource> {
        let mut buffer = [0; SEARCH_BUFFER_SIZE];
        let mut eol_length = 0;
        let mut is_previous_cr = false;
        while !self.source().is_eof() {
            let read = self.source_mut().read(&mut buffer)?.unwrap_or(0);
            self.base.consume_budget(read as i64)?;
            for (index, &byte) in buffer[..read].iter().enumerate() {
                if byte == b'e' {
                    let reset = self.source().offset();
                    let end = reset - read as i64 + index as i64 - eol_length;
                    self.source_mut().seek(end)?;
                    self.base.next_token()?;
                    if self.base.token.is_keyword(Keyword::EndStream) {
                        self.source_mut().seek(start)?;
                        let source = self.random_access(end - start)?;
                        self.source_mut().seek(end)?;
                        return Ok(source);
                    }
                    self.source_mut().seek(reset)?;
                }
                eol_length = match byte {
                    b'\r' => 1,
                    b'\n' if is_previous_cr => 2,
                    b'\n' => 1,
                    _ => 0,
                };
                is_previous_cr = byte == b'\r';
            }
        }
        Err(self.error("End of stream is not found"))
    }

    /// True if LF or CRLF follows the keyword `stream`.
    fn check_stream_spacings(&mut self) -> Result<bool> {
        let input = self.source_mut();
        let mut byte = input.next_byte()?;
        if byte == b'\r' {
            byte = input.next_byte()?;
        }
        if byte != b'\n' {
            input.unread(1)?;
        }
        Ok(byte == b'\n')
    }

    fn check_stream_length(&mut self, length: i64) -> Result<bool> {
        let start = self.source().offset();
        let end = start.wrapping_add(length);
        if end > self.source().stream_length() {
            return Ok(false);
        }
        self.source_mut().seek(end)?;
        self.base.next_token()?;
        let is_valid = self.base.token.is_keyword(Keyword::EndStream);
        self.source_mut().seek(start)?;
        Ok(is_valid)
    }

    fn check_endstream_spacings(
        &mut self,
        stream: &mut CosStream,
        start: i64,
        expected_length: i64,
    ) -> Result<()> {
        self.base.skip_spaces(false)?;
        let length = self.source().offset() - start;
        let input = self.source_mut();
        input.unread(2)?;
        let eol_length = match (input.next_byte()?, input.next_byte()?) {
            (b'\r', b'\n') if length.wrapping_sub(expected_length) > 1 => 2,
            (_, b'\n' | b'\r') => 1,
            _ => {
                stream.endstream_keyword_eol_compliant = false;
                0
            }
        };
        stream.real_stream_size = length - eol_length;
        self.base.next_token()
    }
}
