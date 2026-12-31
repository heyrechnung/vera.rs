// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/filters/COSPredictorDecode.java

use super::buffer::out_of_bounds;
use super::{DecodeParams, FilterBuffer, InFilter};
use crate::stream::ByteStream;
use crate::{Error, Result};

/// `COSPredictorDecode`. It follows every Flate and LZW decoder, also without
/// a predictor, where it passes the data on.
pub struct PredictorDecode {
    input: Box<dyn ByteStream>,
    buffer: FilterBuffer,
    predictor: i8,
    bits_per_component: i32,
    bytes_per_char: i32,
    line_length: usize,
    /// Empty before the first line, which stands for zeros. Lines are allocated
    /// only as far as there is data for them.
    previous_line: Vec<u8>,
    current_line: Vec<u8>,
    stream_ended: bool,
    /// Bytes at the end of `previous_line` that are not delivered yet.
    extra_bytes: Option<usize>,
}

impl PredictorDecode {
    pub fn new(input: Box<dyn ByteStream>, params: &DecodeParams) -> Result<Self> {
        let predictor = params.predictor.int_value(1)? as i8;
        let colors = params.colors.int_value(1)?;
        let bits_per_component = params.bits_per_component.int_value(8)?;
        let columns = params.columns.int_value(1)?;

        let bits_per_char = colors.wrapping_mul(bits_per_component);
        let line_length = columns.wrapping_mul(bits_per_char).wrapping_add(7) / 8;
        Ok(PredictorDecode {
            input,
            buffer: FilterBuffer::new(),
            predictor,
            bits_per_component,
            bytes_per_char: bits_per_char.wrapping_add(7) / 8,
            line_length: usize::try_from(line_length)
                .map_err(|_| Error::runtime("Negative length of predictor line"))?,
            previous_line: Vec::new(),
            current_line: Vec::new(),
            stream_ended: false,
            extra_bytes: None,
        })
    }

    /// Fetches the next block. False at the end of the input.
    fn feed(&mut self) -> Result<bool> {
        if self.buffer.feed(&mut *self.input)?.is_none() {
            self.stream_ended = true;
        }
        Ok(!self.stream_ended)
    }

    /// Fills `current_line`. False if the input ends before; an incomplete line
    /// is dropped.
    fn read_line(&mut self) -> Result<bool> {
        self.current_line.clear();
        let Some(bytes) = self.buffer.pop_array(self.line_length)? else {
            // the predictor tag was popped from an empty buffer
            return if self.feed()? {
                Err(out_of_bounds())
            } else {
                Ok(false)
            };
        };
        self.current_line.extend_from_slice(bytes);
        while self.current_line.len() < self.line_length {
            if !self.feed()? {
                return Ok(false);
            }
            let missing = self.line_length - self.current_line.len();
            let bytes = self.buffer.pop_array(missing)?.ok_or_else(out_of_bounds)?;
            self.current_line.extend_from_slice(bytes);
        }
        Ok(true)
    }

    fn undo_prediction(&mut self, predictor: i8) -> Result<()> {
        let distance = self.bytes_per_char;
        let line = &mut self.current_line;
        let previous = |index: usize| self.previous_line.get(index).copied().unwrap_or(0);
        match predictor {
            2 if self.bits_per_component == 16 => {
                for index in (0..line.len()).step_by(2) {
                    let value = signed_pair(line, index)?;
                    let left = match left_index(index, distance) {
                        Some(left) => signed_pair(line, left)?,
                        None => 0,
                    };
                    let sum = value + left;
                    line[index] = (sum >> 8) as u8;
                    line[index + 1] = sum as u8;
                }
            }
            2 if self.bits_per_component != 8 => {
                let bits = self.bits_per_component;
                return Err(Error::io(format!(
                    "{bits} bits per component can't be processed."
                )));
            }
            2 | 11 => {
                for index in 0..line.len() {
                    let left = left_byte(line, index, distance)?;
                    line[index] = line[index].wrapping_add(left);
                }
            }
            12 => {
                for (byte, up) in line.iter_mut().zip(&self.previous_line) {
                    *byte = byte.wrapping_add(*up);
                }
            }
            13 => {
                for index in 0..line.len() {
                    let left = left_byte(line, index, distance)?;
                    let average = (u16::from(left) + u16::from(previous(index))) / 2;
                    line[index] = line[index].wrapping_add(average as u8);
                }
            }
            14 => {
                for index in 0..line.len() {
                    let left = left_byte(line, index, distance)?;
                    let up_left = left_index(index, distance).map_or(0, previous);
                    let predicted = paeth(left, previous(index), up_left);
                    line[index] = line[index].wrapping_add(predicted);
                }
            }
            // no prediction, also for unknown predictors and tags
            _ => {}
        }
        Ok(())
    }
}

impl InFilter for PredictorDecode {
    /// Can return `Some(0)` once at the end of the data.
    fn decode(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        if self.stream_ended {
            return Ok(None);
        }
        let mut filled = 0;
        if let Some(extra) = self.extra_bytes.take() {
            let start = self.line_length - extra;
            filled = extra.min(buffer.len());
            buffer[..filled].copy_from_slice(&self.previous_line[start..start + filled]);
            if extra >= buffer.len() {
                self.extra_bytes = Some(extra - filled);
                return Ok(Some(filled));
            }
        }
        if self.buffer.size() == 0 {
            self.feed()?;
        }
        if self.predictor == 1 {
            let count = self.buffer.pop_array(buffer.len())?.map(|bytes| {
                buffer[..bytes.len()].copy_from_slice(bytes);
                bytes.len()
            });
            if self.buffer.size() == 0 {
                self.feed()?;
            }
            return Ok(count);
        }
        while !self.stream_ended {
            let mut line_predictor = self.predictor;
            if self.predictor >= 10 {
                if self.buffer.size() == 0 && !self.feed()? {
                    break;
                }
                line_predictor = (self.buffer.pop()? as i8).wrapping_add(10);
            }
            if !self.read_line()? {
                break;
            }
            self.undo_prediction(line_predictor)?;
            if self.line_length == 0 && self.predictor < 10 {
                return Err(Error::Limit("predictor line without content"));
            }
            std::mem::swap(&mut self.current_line, &mut self.previous_line);
            let count = self.line_length.min(buffer.len() - filled);
            buffer[filled..filled + count].copy_from_slice(&self.previous_line[..count]);
            filled += count;
            if count < self.line_length {
                self.extra_bytes = Some(self.line_length - count);
                break;
            }
        }
        Ok(Some(filled))
    }

    fn take_decoded(&mut self, buffer: &mut [u8]) -> usize {
        if self.stream_ended {
            return 0;
        }
        if let Some(extra) = self.extra_bytes {
            let start = self.line_length - extra;
            let count = extra.min(buffer.len());
            buffer[..count].copy_from_slice(&self.previous_line[start..start + count]);
            self.extra_bytes = Some(extra - count);
            return count;
        }
        if self.predictor != 1 {
            return 0;
        }
        // with the last byte, `decode` also fetches the next block
        let available = usize::try_from(self.buffer.size() - 1).unwrap_or(0);
        match self.buffer.pop_array(available.min(buffer.len())) {
            Ok(Some(bytes)) => {
                buffer[..bytes.len()].copy_from_slice(bytes);
                bytes.len()
            }
            _ => 0,
        }
    }

    /// As in Java, the previous line and its undelivered bytes stay.
    fn restart(&mut self) -> Result<()> {
        self.input.reset()?;
        self.buffer.clear();
        self.stream_ended = false;
        Ok(())
    }
}

fn left_index(index: usize, distance: i32) -> Option<usize> {
    usize::try_from(index as i64 - i64::from(distance)).ok()
}

/// A negative distance, which negative `Colors` lead to, points to the right
/// and can leave the line.
fn left_byte(line: &[u8], index: usize, distance: i32) -> Result<u8> {
    match left_index(index, distance) {
        Some(left) => line.get(left).copied().ok_or_else(out_of_bounds),
        None => Ok(0),
    }
}

/// Java does not mask the sign of the lower byte.
fn signed_pair(line: &[u8], index: usize) -> Result<i32> {
    match line.get(index..).unwrap_or(&[]) {
        [high, low, ..] => Ok((i32::from(*high as i8) << 8) + i32::from(*low as i8)),
        _ => Err(out_of_bounds()),
    }
}

fn paeth(left: u8, up: u8, up_left: u8) -> u8 {
    let estimate = i32::from(left) + i32::from(up) - i32::from(up_left);
    let difference = |byte: u8| (estimate - i32::from(byte)).abs();
    if difference(left) <= difference(up) && difference(left) <= difference(up_left) {
        left
    } else if difference(up) <= difference(up_left) {
        up
    } else {
        up_left
    }
}
