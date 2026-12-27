// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>

use zlib_rs::{Inflate, InflateError, InflateFlush};

use super::buffer::out_of_bounds;
use crate::{Error, Result};

const MAX_WINDOW_BITS: u8 = 15;

/// `java.util.zip.Inflater`. The input stays with the caller; only positions
/// are kept here.
///
/// zlib-rs consumes and produces the same bytes per call as the zlib of the
/// JDK, also for damaged data. miniz_oxide does not: it reads ahead and
/// reports errors earlier or later.
pub(super) struct Inflater {
    inflate: Inflate,
    position: usize,
    end: usize,
}

impl Inflater {
    pub(super) fn new() -> Self {
        Inflater {
            inflate: Inflate::new(true, MAX_WINDOW_BITS),
            position: 0,
            end: 0,
        }
    }

    /// `getRemaining()`
    pub(super) fn remaining(&self) -> usize {
        self.end - self.position
    }

    /// `setInput(byte[], int, int)`: the part of `input` from `start` to `end`.
    pub(super) fn set_input(&mut self, input: &[u8], start: usize, end: usize) -> Result<()> {
        input.get(start..end).ok_or_else(out_of_bounds)?;
        self.position = start;
        self.end = end;
        Ok(())
    }

    /// `inflate(byte[], int, int)`. `None` is a `DataFormatException`.
    pub(super) fn inflate(&mut self, input: &[u8], output: &mut [u8]) -> Result<Option<usize>> {
        let input = input
            .get(self.position..self.end)
            .ok_or_else(out_of_bounds)?;
        let consumed = self.inflate.total_in();
        let produced = self.inflate.total_out();
        let result = self
            .inflate
            .decompress(input, output, InflateFlush::SyncFlush);
        self.position += (self.inflate.total_in() - consumed) as usize;
        match result {
            // Java reports a required dictionary through `needsDictionary()`,
            // which veraPDF does not ask for
            Ok(_) | Err(InflateError::NeedDict { .. }) => {
                Ok(Some((self.inflate.total_out() - produced) as usize))
            }
            Err(InflateError::DataError) => Ok(None),
            Err(error) => Err(Error::runtime(error.as_str())),
        }
    }

    /// `reset()`
    pub(super) fn reset(&mut self) {
        self.inflate.reset(true);
        self.position = 0;
        self.end = 0;
    }
}
