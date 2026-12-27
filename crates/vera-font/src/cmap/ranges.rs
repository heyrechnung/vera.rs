// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CIDInterval.java, SingleCIDMapping.java,
// NotDefInterval.java, ToUnicodeInterval.java

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use vera_parser::java::decode_utf16be;

/// What a range assigns to its codes.
pub(super) trait RangeValue: Clone + PartialEq {
    /// The value `distance` codes behind the start of the range.
    fn advance(&self, distance: i64) -> Self;
}

/// CID of the first code. The following codes get the following CIDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Cid(pub i32);

impl RangeValue for Cid {
    fn advance(&self, distance: i64) -> Self {
        Cid(self.0.wrapping_add(distance as i32))
    }
}

/// CID of all codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct NotDefCid(pub i32);

impl RangeValue for NotDefCid {
    fn advance(&self, _: i64) -> Self {
        *self
    }
}

/// UTF-16BE text of the first code as a number of `length` bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct UnicodeNumber {
    pub length: usize,
    pub number: i64,
}

impl RangeValue for UnicodeNumber {
    fn advance(&self, distance: i64) -> Self {
        UnicodeNumber {
            length: self.length,
            number: self.number.wrapping_add(distance),
        }
    }
}

impl UnicodeNumber {
    pub fn text(self) -> String {
        let mut number = self.number;
        let mut bytes = vec![0; self.length];
        for byte in bytes.iter_mut().rev() {
            *byte = number as u8;
            number >>= 8;
        }
        if bytes
            .windows(2)
            .any(|pair| matches!(pair, [0xFF, 0xFE] | [0xFE, 0xFF]))
        {
            return '\u{FFFE}'.to_string();
        }
        match bytes.as_slice() {
            [0, .., last] | [last @ 0] => char::from(*last).to_string(),
            bytes => decode_utf16be(bytes),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Range<V> {
    pub start: i32,
    /// Inclusive.
    pub end: i32,
    pub value: V,
}

impl<V: RangeValue> Range<V> {
    fn value_at(&self, code: i32) -> V {
        self.value.advance(i64::from(code) - i64::from(self.start))
    }
}

/// Ranges in ascending order without overlaps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RangeMap<V> {
    ranges: Vec<Range<V>>,
}

impl<V> Default for RangeMap<V> {
    fn default() -> Self {
        RangeMap { ranges: Vec::new() }
    }
}

impl<V: RangeValue> RangeMap<V> {
    /// Resolves overlaps: the first range that contains a code wins, as in a
    /// linear search through the list.
    pub fn new(mut ranges: Vec<Range<V>>) -> Self {
        ranges.retain(|range| range.start <= range.end);
        let mut by_start: Vec<usize> = (0..ranges.len()).collect();
        by_start.sort_by_key(|&index| ranges[index].start);
        let mut upcoming = by_start.into_iter().peekable();
        let mut open = BinaryHeap::new();
        let mut result = RangeMap::default();
        let mut position = i64::from(i32::MIN);
        loop {
            while let Some(index) =
                upcoming.next_if(|&index| i64::from(ranges[index].start) <= position)
            {
                open.push(Reverse(index));
            }
            let next_start = upcoming.peek().map(|&index| i64::from(ranges[index].start));
            let Some(&Reverse(index)) = open.peek() else {
                match next_start {
                    Some(start) => position = start,
                    None => return result,
                }
                continue;
            };
            let range = &ranges[index];
            let mut end = i64::from(range.end);
            if end < position {
                open.pop();
                continue;
            }
            if let Some(start) = next_start {
                end = end.min(start - 1);
            }
            result.push(Range {
                start: position as i32,
                end: end as i32,
                value: range.value_at(position as i32),
            });
            position = end + 1;
        }
    }

    /// Appends a range behind all others, joined with the last one if possible.
    fn push(&mut self, range: Range<V>) {
        if let Some(last) = self.ranges.last_mut()
            && last.end.checked_add(1) == Some(range.start)
            && last.value_at(range.start) == range.value
        {
            last.end = range.end;
        } else {
            self.ranges.push(range);
        }
    }

    pub fn as_slice(&self) -> &[Range<V>] {
        &self.ranges
    }

    pub fn get(&self, code: i32) -> Option<V> {
        let index = self.ranges.partition_point(|range| range.end < code);
        let range = self.ranges.get(index)?;
        (range.start <= code).then(|| range.value_at(code))
    }
}
