// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/as/filters/ASInFilter.java,
// as/filters/ASFilterFactory.java, cos/filters/COSFilterRegistry.java

mod ascii;
mod buffer;
mod buffered;
mod flate;
mod inflater;
mod lzw;
mod meter;
mod predictor;
mod run_length;

pub use ascii::{Ascii85Decode, AsciiHexDecode, decode_lo_hex};
pub use buffer::FilterBuffer;
pub use buffered::BufferedStream;
pub use meter::OutputMeter;
pub use predictor::PredictorDecode;
pub use run_length::RunLengthDecode;

use std::sync::Arc;

use crate::limits::Budget;
use crate::stream::{ByteStream, StreamWrapper, UndecodedStream, read_bytewise, store_byte};
use crate::{Error, Result};

/// `ASBufferedInFilter.BF_BUFFER_SIZE`
pub const BUFFER_SIZE: usize = 2048;

/// `ASInFilter`: a stream that transforms the bytes of another one. Every
/// filter is a [`ByteStream`].
pub trait InFilter: Send {
    /// `read(byte[] buffer, int size)`
    fn decode(&mut self, buffer: &mut [u8]) -> Result<Option<usize>>;

    /// `read(byte[] buffer, int off, int len)`
    fn decode_array(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        read_bytewise(buffer, |rest| match self.take_decoded(rest) {
            0 => Ok(store_byte(self.read_byte()?, rest)),
            count => Ok(Some(count)),
        })
    }

    /// Copies the next bytes if they are already decoded, exactly as that many
    /// calls of `read_byte` would. May copy fewer than there are.
    fn take_decoded(&mut self, _buffer: &mut [u8]) -> usize {
        0
    }

    /// `reset()`
    fn restart(&mut self) -> Result<()>;
}

impl<T: InFilter + ?Sized> ByteStream for T {
    /// Yields a NUL if the filter has nothing to deliver but is not at its end.
    fn read_byte(&mut self) -> Result<Option<u8>> {
        let mut byte = [0];
        Ok(self.decode(&mut byte)?.map(|_| byte[0]))
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        self.decode(buffer)
    }

    fn read_array(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        self.decode_array(buffer)
    }

    fn read_buffer(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        self.decode(buffer)
    }

    fn skip(&mut self, size: usize) -> Result<usize> {
        let mut chunk = [0; BUFFER_SIZE];
        let mut skipped = 0;
        while skipped < size {
            let wanted = (size - skipped).min(BUFFER_SIZE);
            match self.decode(&mut chunk[..wanted])? {
                Some(count) => skipped += count,
                None => break,
            }
        }
        Ok(skipped)
    }

    fn reset(&mut self) -> Result<()> {
        self.restart()
    }
}

/// An entry of a `DecodeParms` dictionary that Java reads with
/// `getIntegerKey`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IntegerParam {
    #[default]
    Absent,
    Value(i64),
    /// The key exists, but `getIntegerKey` returns null.
    NotAnInteger,
}

impl IntegerParam {
    /// Unboxing null is a `NullPointerException` in Java.
    fn int_value(self, default: i32) -> Result<i32> {
        match self {
            IntegerParam::Absent => Ok(default),
            IntegerParam::Value(value) => Ok(value as i32),
            IntegerParam::NotAnInteger => Err(Error::runtime("Decode parameter is not a number")),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DecodeParams {
    pub predictor: IntegerParam,
    pub colors: IntegerParam,
    pub bits_per_component: IntegerParam,
    pub columns: IntegerParam,
    pub early_change: IntegerParam,
    /// `Name` as returned by `getNameKey`, for the `Crypt` filter.
    pub crypt_filter: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Default)]
pub struct FilterSpec {
    pub name: Vec<u8>,
    pub params: DecodeParams,
}

/// The decoding part of `COSStream.getData`: applies the filters in order and
/// resets the result. After an `is_io` error Java continues with
/// [`UndecodedStream`] over the raw data.
pub fn decode(
    input: Box<dyn ByteStream>,
    filters: &[FilterSpec],
    budget: &Arc<Budget>,
) -> Result<Box<dyn ByteStream>> {
    if filters.len() > budget.limits().max_depth {
        return Err(Error::Limit("filters per stream"));
    }
    let mut stream: Box<dyn ByteStream> = Box::new(StreamWrapper::new(input));
    for filter in filters {
        stream = decode_filter(stream, filter, budget)?;
    }
    stream.reset()?;
    Ok(stream)
}

/// `COSFilterRegistry.getDecodeFilter`
fn decode_filter(
    input: Box<dyn ByteStream>,
    filter: &FilterSpec,
    budget: &Arc<Budget>,
) -> Result<Box<dyn ByteStream>> {
    let meter = OutputMeter::new(budget);
    let params = &filter.params;
    Ok(match filter.name.as_slice() {
        b"Crypt" if matches!(params.crypt_filter.as_deref(), None | Some(b"Identity")) => input,
        b"ASCIIHexDecode" => Box::new(AsciiHexDecode::new(input, meter)),
        b"ASCII85Decode" => Box::new(Ascii85Decode::new(input, meter)),
        b"RunLengthDecode" => Box::new(RunLengthDecode::new(input, meter)),
        b"FlateDecode" => {
            let decoded = flate::FlateDecode::new(input, meter);
            Box::new(PredictorDecode::new(Box::new(decoded), params)?)
        }
        b"LZWDecode" => {
            let early_change = params.early_change;
            let decoded = lzw::LzwDecode::new(input, early_change, meter);
            Box::new(PredictorDecode::new(Box::new(decoded), params)?)
        }
        _ => Box::new(UndecodedStream::new(input)),
    })
}
