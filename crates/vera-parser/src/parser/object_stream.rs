// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/parser/DecodedObjectStreamParser.java

use std::collections::HashMap;

use super::cos_parser::{CosParser, Host};
use crate::Result;
use crate::cos::{CosKey, CosObject};
use crate::source::{ByteSource, SeekableInput};

/// A decoded object stream and where its objects start.
#[derive(Debug)]
pub(crate) struct ObjectStream {
    source: ByteSource,
    offsets: HashMap<i32, i64>,
}

impl ObjectStream {
    /// Reads the table at the start: `count` pairs of number and offset, which
    /// counts from `first`.
    pub fn new(source: ByteSource, count: i32, first: i64, host: Host<'_>) -> Result<Self> {
        let mut parser = CosParser::for_document(SeekableInput::new(source.clone()), host);
        let result = parser.object_offsets(count, first);
        parser.park();
        Ok(ObjectStream {
            source,
            offsets: result?,
        })
    }

    /// Empty if the stream does not contain the object.
    pub fn object(&self, key: CosKey, host: Host<'_>) -> Result<CosObject> {
        let Some(&offset) = self.offsets.get(&key.number) else {
            return Ok(CosObject::empty());
        };
        let mut parser = CosParser::for_document(SeekableInput::new(self.source.clone()), host);
        let result = parser.object_in_stream(key, offset);
        parser.park();
        result
    }
}

impl CosParser<'_, SeekableInput> {
    fn object_offsets(&mut self, count: i32, first: i64) -> Result<HashMap<i32, i64>> {
        self.source_mut().seek(0)?;
        let mut offsets = HashMap::new();
        for _ in 0..count {
            let start = self.source().offset();
            self.base.skip_spaces(false)?;
            self.base.read_number()?;
            let number = self.base.token.integer;
            self.base.skip_spaces(false)?;
            self.base.read_number()?;
            let offset = self.base.token.integer.wrapping_add(first);
            offsets.insert(number as i32, offset);
            if self.source().offset() == start {
                // nothing but the same entry would follow
                break;
            }
        }
        Ok(offsets)
    }

    fn object_in_stream(&mut self, key: CosKey, offset: i64) -> Result<CosObject> {
        self.source_mut().seek(offset)?;
        self.clear();
        self.queues.key_of_current_object = Some(key);
        let mut object = self.next_object()?;
        object.set_object_key(key);
        Ok(object)
    }
}
