// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! Readers for data embedded in a PDF: bytes in, plain structs out.

mod icc_profile;
mod jpeg2000;
mod pkcs7;

pub use icc_profile::{IccProfile, StreamKind};
pub use jpeg2000::{Jpeg2000, JpxColorSpace};
pub use pkcs7::Pkcs7;

use vera_parser::stream::ByteStream;
use vera_parser::{Error, Result};

/// Largest `byte[]` a 64-bit HotSpot JVM can create, whatever the heap size.
const MAX_ARRAY_LENGTH: i32 = i32::MAX - 2;

/// Checks a length that Java passes to `new byte[length]` before it reads.
/// Lengths that only fail with a small heap are accepted.
fn check_array_length(length: i32) -> Result<()> {
    if length < 0 {
        return Err(Error::runtime(format!(
            "NegativeArraySizeException: {length}"
        )));
    }
    if length > MAX_ARRAY_LENGTH {
        return Err(Error::Limit("array size"));
    }
    Ok(())
}

/// `stream.read(new byte[length], length)`. The length comes from the data and
/// may be far too large, so the buffer grows with what is really there.
fn read_up_to(stream: &mut dyn ByteStream, length: usize) -> Result<Vec<u8>> {
    const CHUNK: usize = 1 << 16;
    let mut data = Vec::new();
    loop {
        let start = data.len();
        let wanted = (length - start).min(CHUNK);
        data.resize(start + wanted, 0);
        let count = stream.read(&mut data[start..])?.unwrap_or(0);
        data.truncate(start + count);
        if count < CHUNK {
            return Ok(data);
        }
    }
}
