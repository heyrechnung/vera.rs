// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/filters/RunLengthDecode.java

use super::buffer::out_of_bounds;
use super::{FilterBuffer, InFilter, OutputMeter};
use crate::Result;
use crate::stream::ByteStream;

/// `RunLengthDecode`. The end marker 128 is taken for a run of 129 bytes.
pub struct RunLengthDecode {
    input: Box<dyn ByteStream>,
    buffer: FilterBuffer,
    /// Survives `reset()`, like the leftover.
    stream_ended: bool,
    /// Decoded bytes that did not fit into the last buffer.
    leftover: Vec<u8>,
    meter: OutputMeter,
}

impl RunLengthDecode {
    pub fn new(input: Box<dyn ByteStream>, meter: OutputMeter) -> Self {
        RunLengthDecode {
            input,
            buffer: FilterBuffer::new(),
            stream_ended: false,
            leftover: Vec::new(),
            meter,
        }
    }

    /// Fetches the next block. False at the end of the input.
    fn feed(&mut self) -> Result<bool> {
        if self.buffer.feed(&mut *self.input)?.is_none() {
            self.stream_ended = true;
        }
        Ok(!self.stream_ended)
    }

    /// Decodes the next run into `leftover`. False if the input ends before; an
    /// incomplete run is dropped.
    fn next_run(&mut self) -> Result<bool> {
        if self.buffer.size() == 0 && !self.feed()? {
            return Ok(false);
        }
        let length = self.buffer.pop()? as i8;
        if self.buffer.size() == 0 && !self.feed()? {
            return Ok(false);
        }
        if length < 0 {
            let value = self.buffer.pop()?;
            self.leftover
                .resize(1 + usize::from(length.unsigned_abs()), value);
            return Ok(true);
        }
        let count = length as usize + 1;
        let mut run = Vec::with_capacity(count);
        match self.buffer.pop_array(count)? {
            Some(bytes) => run.extend_from_slice(bytes),
            // the length was popped from an empty buffer
            None => {
                return if self.feed()? {
                    Err(out_of_bounds())
                } else {
                    Ok(false)
                };
            }
        }
        while run.len() < count {
            if !self.feed()? {
                return Ok(false);
            }
            let bytes = self
                .buffer
                .pop_array(count - run.len())?
                .ok_or_else(out_of_bounds)?;
            run.extend_from_slice(bytes);
        }
        self.leftover = run;
        Ok(true)
    }

    fn read_runs(&mut self, output: &mut [u8]) -> Result<Option<usize>> {
        if self.stream_ended {
            return Ok(None);
        }
        let had_leftover = !self.leftover.is_empty();
        let mut filled = self.take_leftover(output);
        if had_leftover && filled == output.len() {
            return Ok(Some(filled));
        }
        if self.buffer.size() == 0 {
            self.feed()?;
        }
        while !self.stream_ended && self.leftover.is_empty() && self.next_run()? {
            filled += self.take_leftover(&mut output[filled..]);
        }
        Ok(Some(filled))
    }

    fn take_leftover(&mut self, output: &mut [u8]) -> usize {
        let count = self.leftover.len().min(output.len());
        for (target, byte) in output.iter_mut().zip(self.leftover.drain(..count)) {
            *target = byte;
        }
        count
    }
}

impl InFilter for RunLengthDecode {
    /// Can return `Some(0)` once at the end of the data.
    fn decode(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        let count = self.read_runs(buffer)?;
        self.meter.add(count.unwrap_or(0))?;
        Ok(count)
    }

    fn restart(&mut self) -> Result<()> {
        self.input.reset()?;
        self.buffer.clear();
        self.meter.restart();
        Ok(())
    }
}
