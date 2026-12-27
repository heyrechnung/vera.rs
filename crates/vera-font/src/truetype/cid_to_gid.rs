// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CIDToGIDMapping.java

use vera_parser::limits::Memory;
use vera_parser::stream::ByteStream;
use vera_parser::{Error, Result};

/// Estimated bytes of an entry, also while the mapping is used.
const ENTRY_BYTES: usize = 16;

/// `CIDToGIDMap` of a CIDFontType2 font.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CidToGidMapping {
    /// The default if the entry is missing or neither a stream nor `Identity`.
    Identity,
    Custom(Vec<u16>),
}

impl CidToGidMapping {
    /// `memory` has to live as long as the mapping.
    ///
    /// Reads the decoded `CIDToGIDMap` stream. A single byte at the end is the
    /// high byte of the last entry.
    pub fn from_stream(stream: &mut dyn ByteStream, memory: &Memory) -> Result<Self> {
        let mut mapping = Vec::new();
        while let Some(high) = stream.read_byte()? {
            let low = stream.read_byte()?;
            memory.add(ENTRY_BYTES)?;
            mapping.push(u16::from_be_bytes([high, low.unwrap_or(0)]));
            if low.is_none() {
                break;
            }
        }
        Ok(CidToGidMapping::Custom(mapping))
    }

    /// `getGID`: 0 behind the end of the mapping.
    pub(super) fn gid(&self, cid: i32) -> Result<i32> {
        match self {
            CidToGidMapping::Identity => Ok(cid),
            CidToGidMapping::Custom(mapping) => {
                let index = usize::try_from(cid).map_err(|_| Error::runtime("CID is negative"))?;
                Ok(mapping.get(index).copied().unwrap_or(0).into())
            }
        }
    }

    pub(super) fn contains(&self, cid: i32) -> bool {
        match self {
            CidToGidMapping::Identity => true,
            CidToGidMapping::Custom(mapping) => {
                usize::try_from(cid).is_ok_and(|cid| cid < mapping.len())
            }
        }
    }
}
