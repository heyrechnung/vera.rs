// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/xref,
// org/verapdf/parser/XrefStreamParser.java

use std::collections::BTreeMap;

use crate::cos::{CosDictionary, CosKey, CosObject, CosStream, CosTrailer, CosValue, FilterFlags};
use crate::filter::BUFFER_SIZE;
use crate::java::JavaHashMap;
use crate::stream::ByteStream;
use crate::{Error, Result};

/// `COSXRefEntry`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct XrefEntry {
    pub offset: i64,
    pub generation: i32,
    /// Anything but `n` counts as free.
    pub kind: u8,
}

pub(crate) const FIRST_XREF_ENTRY: XrefEntry = XrefEntry {
    offset: 0,
    generation: 65535,
    kind: b'f',
};

/// `COSXRefSection`: one entry per object number, the last one wins.
#[derive(Debug)]
pub(crate) struct XrefSection {
    entries: BTreeMap<i32, XrefEntry>,
    max_entries: usize,
}

impl XrefSection {
    pub fn new(max_entries: usize) -> Self {
        XrefSection {
            entries: BTreeMap::from([(0, FIRST_XREF_ENTRY)]),
            max_entries,
        }
    }

    pub fn add_entry(&mut self, number: i32, entry: XrefEntry) -> Result<()> {
        self.entries.insert(number, entry);
        if self.entries.len() > self.max_entries {
            return Err(Error::Limit("xref entries"));
        }
        Ok(())
    }

    /// Applies this section on top of older ones. A free entry only removes
    /// the object with the previous generation.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn add_to<T>(&self, objects: &mut JavaHashMap<CosKey, T>, with_offset: impl Fn(i64) -> T) {
        for (&number, entry) in &self.entries {
            if entry.kind == b'n' {
                objects.insert(
                    CosKey::new(number, entry.generation),
                    with_offset(entry.offset),
                );
            } else {
                objects.remove(&CosKey::new(number, entry.generation.wrapping_sub(1)));
            }
        }
    }
}

/// `COSXRefInfo`
#[derive(Debug)]
pub(crate) struct XrefInfo {
    pub start_xref: i64,
    pub section: XrefSection,
    pub trailer: CosTrailer,
}

/// `parseStreamAndTrailer()`: reads the entries and the trailer of an xref
/// stream. An entry of an object stream has the negative number of that stream
/// as its offset.
pub(crate) fn parse_xref_stream(stream: &CosStream, info: &mut XrefInfo) -> Result<()> {
    let mut data = stream.data(FilterFlags::Decode)?;
    let dictionary = stream.dictionary();
    let mut numbers = object_numbers(dictionary)?;
    parse_entries(data.as_mut(), dictionary, &mut numbers, &mut info.section)?;
    info.trailer = trailer(dictionary)?;
    Ok(())
}

/// Java follows a reference before the document can load objects.
pub(super) fn direct(value: CosObject) -> Result<CosObject> {
    if value.is_indirect() {
        return Err(Error::runtime("Reference followed while the xref is read"));
    }
    Ok(value)
}

fn object_numbers(dictionary: &CosDictionary) -> Result<impl Iterator<Item = i64> + use<>> {
    let index = direct(dictionary.key("Index"))?;
    let bounds = if index.is_empty() {
        vec![CosObject::from(0), dictionary.key("Size")]
    } else {
        match index.as_array() {
            Some(index) if index.len() % 2 == 0 => index.items().to_vec(),
            _ => {
                return Err(Error::io(
                    "Index array in xref stream has odd amount of elements.",
                ));
            }
        }
    };
    let bounds = bounds
        .into_iter()
        .map(|bound| {
            direct(bound)?
                .integer()
                .ok_or_else(|| Error::io("Failed to initialize objects ids"))
        })
        .collect::<Result<Vec<i64>>>()?;
    let sections: Vec<(i64, i64)> = bounds
        .chunks_exact(2)
        .map(|bounds| (bounds[0], bounds[1]))
        .collect();
    // Java lists all numbers first, whether there are entries for them or not
    let count = sections
        .iter()
        .fold(0, |sum: i64, (_, count)| sum.saturating_add(*count.max(&0)));
    if count >= i64::from(i32::MAX) {
        return Err(Error::Limit("object numbers of an xref stream"));
    }
    Ok(sections
        .into_iter()
        .flat_map(|(first, count)| (0..count.max(0)).map(move |index| first.wrapping_add(index))))
}

fn field_widths(dictionary: &CosDictionary) -> Result<[usize; 3]> {
    let widths = direct(dictionary.key("W"))?;
    let widths = match widths.as_array() {
        Some(widths) if widths.len() == 3 => widths,
        _ => return Err(Error::io("W array in xref shall have 3 elements.")),
    };
    let mut result = [0; 3];
    for (result, width) in result.iter_mut().zip(widths.items()) {
        let width = direct(width.clone())?
            .integer()
            .ok_or_else(|| Error::io("Object of W array shall contain an Integer"))?;
        *result = usize::try_from(width as i32)
            .map_err(|_| Error::runtime(format!("{}", width as i32)))?;
    }
    if result.iter().sum::<usize>() > i32::MAX as usize {
        return Err(Error::Limit("width of an xref entry"));
    }
    Ok(result)
}

fn parse_entries(
    data: &mut dyn ByteStream,
    dictionary: &CosDictionary,
    numbers: &mut impl Iterator<Item = i64>,
    section: &mut XrefSection,
) -> Result<()> {
    let widths = field_widths(dictionary)?;
    let entry_size: usize = widths.iter().sum();
    let mut chunk = [0; BUFFER_SIZE];
    let mut buffer = Vec::new();
    let mut number = numbers.next();
    while let Some(read) = data.read(&mut chunk)? {
        if number.is_none() {
            // the rest is only read because a decoder may fail
            continue;
        }
        buffer.extend_from_slice(&chunk[..read]);
        let mut position = 0;
        while let Some(current) = number {
            let Some(entry) = buffer.get(position..position + entry_size) else {
                break;
            };
            add_entry(current as i32, entry, widths, section)?;
            position += entry_size;
            number = numbers.next();
        }
        buffer.drain(..position);
    }
    Ok(())
}

fn add_entry(
    number: i32,
    entry: &[u8],
    [type_width, first_width, _]: [usize; 3],
    section: &mut XrefSection,
) -> Result<()> {
    let (entry_type, fields) = entry.split_at(type_width);
    let (first, second) = fields.split_at(first_width);
    let entry_type = if entry_type.is_empty() {
        1
    } else {
        number_from_bytes(entry_type) as i32
    };
    let (offset, generation) = match entry_type {
        0 => return Ok(()),
        1 => (number_from_bytes(first), number_from_bytes(second) as i32),
        2 => (number_from_bytes(first).wrapping_neg(), 0),
        _ => return Err(Error::io("Error in parsing xref stream")),
    };
    section.add_entry(
        number,
        XrefEntry {
            offset,
            generation,
            kind: b'n',
        },
    )
}

/// `numberFromBytes`: shifts as `int`, so the fourth byte from the end can make
/// the number negative and bytes before it count again from the lowest one.
fn number_from_bytes(bytes: &[u8]) -> i64 {
    bytes
        .iter()
        .rev()
        .enumerate()
        .fold(0, |sum: i64, (index, &byte)| {
            let shift = (index % 4) as u32 * 8;
            sum.wrapping_add(i64::from(i32::from(byte).wrapping_shl(shift)))
        })
}

fn trailer(dictionary: &CosDictionary) -> Result<CosTrailer> {
    let integer = |key: &str| match dictionary.key(key).value() {
        CosValue::Empty => Ok(None),
        CosValue::Integer(value) => Ok(Some(*value)),
        _ => Err(Error::runtime(format!(
            "Entry {key} of an xref stream is not an integer"
        ))),
    };
    let mut result = CosDictionary::new();
    if let Some(size) = integer("Size")? {
        result.set_integer_key("Size", size);
    }
    if let Some(prev) = integer("Prev")?.filter(|&prev| prev != 0) {
        result.set_integer_key("Prev", prev);
    }
    for key in ["Root", "Encrypt", "Info", "ID"] {
        let value = dictionary.key(key);
        if !value.is_empty() {
            result.set_key(key, value);
        }
    }
    Ok(CosTrailer::new(result.into()))
}
