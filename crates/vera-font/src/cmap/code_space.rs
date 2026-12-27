// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CodeSpace.java

use vera_parser::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(super) struct CodeSpace {
    begin: Box<[u8]>,
    end: Box<[u8]>,
}

impl CodeSpace {
    /// An invalid pair becomes a code space of length 0.
    pub fn new(begin: &[u8], end: &[u8]) -> Self {
        if begin.len() != end.len() || begin.iter().zip(end).any(|(begin, end)| begin > end) {
            return CodeSpace::default();
        }
        CodeSpace {
            begin: begin.into(),
            end: end.into(),
        }
    }

    pub fn length(&self) -> usize {
        self.begin.len()
    }

    fn bounds(&self) -> impl Iterator<Item = (u8, u8)> {
        self.begin.iter().copied().zip(self.end.iter().copied())
    }

    pub fn contains(&self, code: &[u8]) -> bool {
        self.length() == code.len() && self.matches_prefix(code)
    }

    /// `isPartialMatch` for every byte read so far. A byte behind the end of
    /// the code space is a `VeraPDFParserException` if all others match.
    pub fn is_partial_match(&self, code: &[u8]) -> Result<bool> {
        if !self.matches_prefix(code) {
            return Ok(false);
        }
        if code.len() > self.length() {
            return Err(Error::runtime("Position is behind the code space"));
        }
        Ok(true)
    }

    fn matches_prefix(&self, code: &[u8]) -> bool {
        self.bounds()
            .zip(code)
            .all(|((begin, end), byte)| (begin..=end).contains(byte))
    }

    pub fn overlaps(&self, other: &Self) -> bool {
        self.bounds()
            .zip(other.bounds())
            .all(|((begin, end), (other_begin, other_end))| {
                other_begin <= end && other_end >= begin
            })
    }
}
