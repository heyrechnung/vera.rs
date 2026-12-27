// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/pdfa/parsers/pkcs7/IndefiniteLengthConverter.java

use vera_parser::Error;

use super::{DerError, DerResult};

/// Java handles end markers that directly follow each other by recursion and
/// overflows its stack.
const MAX_CONSECUTIVE_END_MARKERS: usize = 10_000;

/// `convertBytes`: rewrites the first value of `data`, which has an indefinite
/// length, with definite lengths. At most `max_rest` of the bytes behind it are
/// appended. `None` if the value is not complete.
pub(super) fn convert(data: &[u8], max_rest: usize) -> DerResult<Option<Vec<u8>>> {
    let Some((end, lengths, added)) = resolve_lengths(data)? else {
        return Ok(None);
    };
    let mut result = Vec::with_capacity(end.saturating_add_signed(added));
    let mut lengths = lengths.into_iter();
    let mut position = 0;
    let mut end_markers = 0;
    while position < end {
        if is_end_marker(data, position) {
            position += 2;
            end_markers += 1;
            if end_markers > MAX_CONSECUTIVE_END_MARKERS {
                return Err(DerError::Fatal(Error::Limit("nested indefinite lengths")));
            }
            continue;
        }
        end_markers = 0;
        result.push(data[position]);
        position += 1;
        if data.get(position) == Some(&0x80) {
            position += 1;
            result.extend_from_slice(&len_bytes(lengths.next().unwrap_or_default()));
            continue;
        }
        let Some(length) = read_length(data, &mut position)? else {
            return Ok(None);
        };
        result.extend_from_slice(&len_bytes(length));
        result.extend_from_slice(data.get(position..position + length).unwrap_or_default());
        position += length;
    }
    // Lengths that were not in their shortest form make the value shorter than
    // Java expects. The gap at the end stays zero.
    result.resize(end.saturating_add_signed(added), 0);
    let rest = &data[end..];
    result.extend_from_slice(&rest[..rest.len().min(max_rest)]);
    Ok(Some(result))
}

/// End of the first value, the definite lengths in order of appearance and the
/// number of bytes they add.
fn resolve_lengths(data: &[u8]) -> DerResult<Option<(usize, Vec<usize>, isize)>> {
    struct Open {
        index: usize,
        start: usize,
        /// Bytes added by the resolved lengths inside.
        added: isize,
    }
    let mut lengths = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    let mut position = 0;
    while position + 2 <= data.len() {
        if is_end_marker(data, position) {
            let section = open.pop().ok_or(DerError::Io)?;
            let length = (position - section.start).saturating_add_signed(section.added);
            lengths[section.index] = length;
            // The marker (2 bytes) and the length byte 0x80 are replaced.
            let added = section.added + len_bytes(length).len().cast_signed() - 3;
            position += 2;
            match open.last_mut() {
                Some(parent) => parent.added += added,
                None => return Ok(Some((position, lengths, added))),
            }
            continue;
        }
        position += 1;
        if data[position] == 0x80 {
            position += 1;
            open.push(Open {
                index: lengths.len(),
                start: position,
                added: 0,
            });
            lengths.push(0);
            continue;
        }
        let Some(length) = read_length(data, &mut position)? else {
            return Ok(None);
        };
        position += length;
        if position > i32::MAX as usize {
            // The int position turns negative and is used as an index.
            return Err(DerError::ArrayIndex);
        }
    }
    Ok(None)
}

fn is_end_marker(data: &[u8], position: usize) -> bool {
    data.get(position..position + 2) == Some(&[0, 0])
}

/// `parseLen` for a definite length. `None` if the data ends too early.
fn read_length(data: &[u8], position: &mut usize) -> DerResult<Option<usize>> {
    let Some(&first) = data.get(*position) else {
        return Ok(None);
    };
    *position += 1;
    if first & 0x80 == 0 {
        return Ok(Some(first.into()));
    }
    let count = usize::from(first & 0x7F);
    if count > 4 {
        return Err(DerError::Io);
    }
    // One byte more than the length itself has to follow.
    if data.len() - *position < count + 1 {
        return Ok(None);
    }
    let mut length = 0i32;
    for &byte in &data[*position..*position + count] {
        length = (length << 8) | i32::from(byte);
    }
    *position += count;
    usize::try_from(length).map(Some).map_err(|_| DerError::Io)
}

/// `getLenBytes`
pub(super) fn len_bytes(length: usize) -> Vec<u8> {
    if length < 0x80 {
        return vec![length as u8];
    }
    let bytes = length.to_be_bytes();
    let first = bytes.iter().position(|&byte| byte != 0).unwrap_or_default();
    let mut result = vec![0x80 | (bytes.len() - first) as u8];
    result.extend_from_slice(&bytes[first..]);
    result
}
