// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/filters/COSFilterFlateDecode.java

use super::inflater::Inflater;
use super::{FilterBuffer, InFilter, OutputMeter};
use crate::stream::ByteStream;
use crate::{Error, Result};

pub(super) struct FlateDecode {
    input: Box<dyn ByteStream>,
    buffer: FilterBuffer,
    /// End of the inflater input in `buffer`.
    buffer_size: usize,
    inflater: Inflater,
    meter: OutputMeter,
}

impl FlateDecode {
    pub(super) fn new(input: Box<dyn ByteStream>, meter: OutputMeter) -> Self {
        FlateDecode {
            input,
            buffer: FilterBuffer::new(),
            buffer_size: 0,
            inflater: Inflater::new(),
            meter,
        }
    }

    fn read_block(&mut self, output: &mut [u8]) -> Result<Option<usize>> {
        let mut fed = 0;
        if self.inflater.remaining() == 0 {
            let Some(count) = self.buffer.feed(&mut *self.input)? else {
                return Ok(None);
            };
            fed = count;
            self.buffer_size = fed;
            self.inflater.set_input(self.buffer.bytes(), 0, fed)?;
        }
        let start = self.buffer_size - self.inflater.remaining();

        let mut inflated = self.inflater.inflate(self.buffer.bytes(), output)?;
        if inflated == Some(0) {
            let Some(added) = self.buffer.add(&mut *self.input)? else {
                return Ok(None);
            };
            // If nothing was fed above, the added bytes lie behind this range and
            // zlib gets old input again.
            self.buffer_size = fed + added;
            self.inflater
                .set_input(self.buffer.bytes(), 0, self.buffer_size)?;
            inflated = self.inflater.inflate(self.buffer.bytes(), output)?;
        }
        match inflated {
            Some(count) => Ok(Some(count)),
            None => self.read_by_byte(start, output),
        }
    }

    /// Salvages what precedes the damaged data in the current input block. The
    /// inflater starts over, so this only helps if the stream starts in this
    /// block. The last byte before the damage is lost, because zlib already
    /// looks at the next code when it delivers a byte.
    fn read_by_byte(&mut self, start: usize, output: &mut [u8]) -> Result<Option<usize>> {
        self.inflater.reset();
        self.inflater
            .set_input(self.buffer.bytes(), start, self.buffer_size)?;
        for (count, byte) in output.chunks_exact_mut(1).enumerate() {
            match self.inflater.inflate(self.buffer.bytes(), byte)? {
                None => return Ok((count > 0).then_some(count)),
                Some(1) => {}
                Some(_) => break,
            }
        }
        Err(Error::io("Can't decode Flate encoded data"))
    }
}

impl InFilter for FlateDecode {
    fn decode(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        let count = self.read_block(buffer)?;
        self.meter.add(count.unwrap_or(0))?;
        Ok(count)
    }

    fn restart(&mut self) -> Result<()> {
        self.input.reset()?;
        self.buffer.clear();
        self.inflater.reset();
        self.meter.restart();
        Ok(())
    }
}
