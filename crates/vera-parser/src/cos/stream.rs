// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/COSStream.java

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use super::filters::{CosFilters, DecodeStep};
use super::{CosArray, CosDictionary, CosObject, CosString, CosValue};
use crate::filter::{self, BUFFER_SIZE, DecodeParams, FilterSpec, IntegerParam};
use crate::limits::Budget;
use crate::source::{ByteSource, SeekableInput};
use crate::stream::{ByteStream, StreamWrapper, UndecodedStream};
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterFlags {
    RawData,
    Decode,
    Decrypt,
    DecryptAndDecode,
}

/// Puts the decryption filter of the document over the bytes of a stream.
pub(crate) trait StreamDecryptor: Send + Sync {
    fn decrypt(&self, input: Box<dyn ByteStream>) -> Result<Box<dyn ByteStream>>;
}

/// Follows a reference, any other object is returned as it is.
pub(crate) type Direct<'a> = dyn FnMut(&CosObject) -> Result<CosObject> + 'a;

#[derive(Clone)]
pub struct CosStream {
    pub(crate) dictionary: CosDictionary,
    /// Bytes between `stream` and `endstream`, still encrypted if there is a
    /// decryptor.
    pub(crate) source: ByteSource,
    pub(crate) decryptor: Option<Arc<dyn StreamDecryptor>>,
    pub(crate) flags: FilterFlags,
    pub(crate) stream_keyword_crlf_compliant: bool,
    pub(crate) endstream_keyword_eol_compliant: bool,
    pub(crate) real_stream_size: i64,
}

impl CosStream {
    /// `construct(COSDictionary, ASInputStream, FilterFlags)`
    pub fn new(dictionary: CosDictionary, source: ByteSource, flags: FilterFlags) -> Self {
        CosStream {
            dictionary,
            source,
            decryptor: None,
            flags,
            stream_keyword_crlf_compliant: true,
            endstream_keyword_eol_compliant: true,
            real_stream_size: 0,
        }
    }

    pub fn dictionary(&self) -> &CosDictionary {
        &self.dictionary
    }

    pub fn filter_flags(&self) -> FilterFlags {
        self.flags
    }

    pub fn is_stream_keyword_crlf_compliant(&self) -> bool {
        self.stream_keyword_crlf_compliant
    }

    /// `isEndstreamKeywordCRLFCompliant()`
    pub fn is_endstream_keyword_eol_compliant(&self) -> bool {
        self.endstream_keyword_eol_compliant
    }

    pub fn real_stream_size(&self) -> i64 {
        self.real_stream_size
    }

    pub fn filters(&self) -> CosFilters {
        CosFilters::new(&self.dictionary.key("Filter"))
    }

    /// Bytes as they are in the file: still encrypted in an encrypted document.
    pub fn source(&self) -> &ByteSource {
        &self.source
    }

    /// The budget of the document that contains the stream.
    pub fn budget(&self) -> &Arc<Budget> {
        self.source.budget()
    }

    /// The undecoded bytes, decrypted. They keep the kind of the source.
    pub fn raw_source(&self) -> Result<ByteSource> {
        if self.decryptor.is_none() {
            return Ok(self.source.clone());
        }
        Ok(ByteSource::with_budget(
            self.raw_bytes()?.into_owned().into(),
            self.source.kind(),
            self.budget(),
        ))
    }

    /// `getStringFromTextStream()`: the undecoded bytes as a string, empty after
    /// an error.
    pub fn string_from_text_stream(&self) -> CosString {
        CosString::new(self.raw_bytes().unwrap_or_default(), false)
    }

    /// `getData`: after an I/O error Java reads the raw data through a stream
    /// that behaves like an unknown filter. Runtime errors of a decoder reach the caller.
    pub fn data(&self, flags: FilterFlags) -> Result<Box<dyn ByteStream>> {
        self.data_with(flags, &mut |object| Ok(object.direct_base()))
    }

    /// Like [`Self::data`], for code that runs while the document loads objects.
    pub(crate) fn data_with(
        &self,
        flags: FilterFlags,
        direct: &mut Direct<'_>,
    ) -> Result<Box<dyn ByteStream>> {
        let stream = if flags == FilterFlags::RawData || self.flags != FilterFlags::RawData {
            self.raw_data()
        } else {
            self.decoded_data(direct)
        };
        match stream {
            Err(error) if error.is_io() => Ok(Box::new(UndecodedStream::new(self.open()?))),
            result => result,
        }
    }

    fn open(&self) -> Result<Box<dyn ByteStream>> {
        let input = Box::new(SeekableInput::new(self.source.clone()));
        match &self.decryptor {
            Some(decryptor) => decryptor.decrypt(input),
            None => Ok(input),
        }
    }

    fn raw_data(&self) -> Result<Box<dyn ByteStream>> {
        let mut stream = self.open()?;
        stream.reset()?;
        Ok(Box::new(StreamWrapper::new(stream)))
    }

    fn decoded_data(&self, direct: &mut Direct<'_>) -> Result<Box<dyn ByteStream>> {
        let entries = self.direct_filters(direct)?;
        let steps =
            CosFilters::new(&entries.key("Filter")).decode_steps(&entries.key("DecodeParms"))?;
        let filters = steps
            .into_iter()
            .map(|step| filter_spec(step, direct))
            .collect::<Result<Vec<FilterSpec>>>()?;
        filter::decode(self.open()?, &filters, self.budget())
    }

    /// `Filter` and `DecodeParms` without references, apart from the entries
    /// of the parameters.
    pub(crate) fn direct_filters(&self, direct: &mut Direct<'_>) -> Result<CosDictionary> {
        let mut entries = CosDictionary::new();
        for key in ["Filter", "DecodeParms"] {
            let mut value = follow(&self.dictionary.key(key), direct)?;
            if let CosValue::Array(array) = value.value() {
                let items = array.items().iter().map(|item| follow(item, direct));
                value = CosArray::new(items.collect::<Result<_>>()?).into();
            }
            entries.set_key(key, value);
        }
        Ok(entries)
    }

    fn raw_bytes(&self) -> Result<Cow<'_, [u8]>> {
        if self.decryptor.is_none() {
            return Ok(Cow::Borrowed(self.source.as_slice()));
        }
        let mut stream = self.raw_data()?;
        let mut data = Vec::with_capacity(self.source.len());
        let mut chunk = [0; BUFFER_SIZE];
        while let Some(count) = stream.read(&mut chunk)? {
            data.extend_from_slice(&chunk[..count]);
        }
        Ok(Cow::Owned(data))
    }

    /// `equalsStreams`: false if one of the streams cannot be read.
    pub(super) fn has_same_bytes(&self, other: &CosStream) -> bool {
        match (self.raw_bytes(), other.raw_bytes()) {
            (Ok(bytes), Ok(other_bytes)) => bytes == other_bytes,
            _ => false,
        }
    }
}

/// `getDirect()`, but keeps a reference that leads to nothing. Java treats such
/// an entry differently from a missing one.
fn follow(object: &CosObject, direct: &mut Direct<'_>) -> Result<CosObject> {
    let target = direct(object)?;
    Ok(
        if matches!(target.value(), CosValue::Empty | CosValue::Null) {
            object.clone()
        } else {
            target
        },
    )
}

/// Parameters that the filter does not use may refer to damaged objects.
fn filter_spec(step: DecodeStep, direct: &mut Direct<'_>) -> Result<FilterSpec> {
    let name = step
        .name
        .map(|name| name.as_bytes().to_vec())
        .unwrap_or_default();
    let mut params = DecodeParams::default();
    let mut integer = |key: &str| {
        if !step.params.known_key(key) {
            return Ok(IntegerParam::Absent);
        }
        let value = direct(&step.params.key(key))?.integer();
        Ok::<_, Error>(value.map_or(IntegerParam::NotAnInteger, IntegerParam::Value))
    };
    match name.as_slice() {
        b"FlateDecode" | b"LZWDecode" => {
            if name == b"LZWDecode" {
                params.early_change = integer("EarlyChange")?;
            }
            params.predictor = integer("Predictor")?;
            params.colors = integer("Colors")?;
            params.bits_per_component = integer("BitsPerComponent")?;
            params.columns = integer("Columns")?;
        }
        b"Crypt" => {
            let crypt_filter = direct(&step.params.key("Name"))?;
            params.crypt_filter = crypt_filter.name().map(|name| name.as_bytes().to_vec());
        }
        _ => {}
    }
    Ok(FilterSpec { name, params })
}

impl fmt::Debug for CosStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CosStream")
            .field("dictionary", &self.dictionary)
            .field("source_len", &self.source.len())
            .field("flags", &self.flags)
            .finish_non_exhaustive()
    }
}
