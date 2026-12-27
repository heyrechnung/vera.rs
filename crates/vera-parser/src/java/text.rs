// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! Decoders with the replacement behaviour of `new String(byte[], Charset)`.
//! A Java string never holds unpaired surrogates here, so `String` fits.

use std::cmp::Ordering;

use super::JavaHash;

/// ISO-8859-1
pub fn decode_latin1(bytes: &[u8]) -> String {
    bytes.iter().copied().map(char::from).collect()
}

/// `String.hashCode()` of an ISO-8859-1 string.
pub fn latin1_hash(bytes: &[u8]) -> i32 {
    bytes.iter().fold(0i32, |hash, &byte| {
        hash.wrapping_mul(31).wrapping_add(i32::from(byte))
    })
}

/// `String.compareTo`: by UTF-16 code unit.
pub fn compare_strings(left: &str, right: &str) -> Ordering {
    left.encode_utf16().cmp(right.encode_utf16())
}

impl JavaHash for str {
    fn java_hash(&self) -> i32 {
        self.encode_utf16().fold(0i32, |hash, unit| {
            hash.wrapping_mul(31).wrapping_add(i32::from(unit))
        })
    }

    fn java_compare(&self, other: &Self) -> Ordering {
        compare_strings(self, other)
    }
}

impl JavaHash for String {
    fn java_hash(&self) -> i32 {
        self.as_str().java_hash()
    }

    fn java_compare(&self, other: &Self) -> Ordering {
        compare_strings(self, other)
    }
}

/// UTF-8. Unlike `String::from_utf8_lossy`, an encoded surrogate becomes a
/// single U+FFFD.
pub fn decode_utf8(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    let mut text = String::with_capacity(bytes.len());
    let mut rest = bytes;
    while !rest.is_empty() {
        let (decoded, length) = next_utf8_char(rest);
        text.push(decoded.unwrap_or(char::REPLACEMENT_CHARACTER));
        rest = rest.get(length..).unwrap_or_default();
    }
    text
}

fn is_continuation(byte: u8) -> bool {
    byte & 0xC0 == 0x80
}

/// The next char, or `None` with the number of bytes one U+FFFD stands for.
fn next_utf8_char(bytes: &[u8]) -> (Option<char>, usize) {
    let (first, tail) = match bytes {
        [] => return (None, 1),
        [first, tail @ ..] => (*first, tail),
    };
    match first {
        0x00..=0x7F => (Some(char::from(first)), 1),
        0xC2..=0xDF => match tail {
            [second, ..] if is_continuation(*second) => (
                char::from_u32(u32::from(first & 0x1F) << 6 | u32::from(second & 0x3F)),
                2,
            ),
            _ => (None, 1),
        },
        0xE0..=0xEF => {
            let valid_second =
                |second: u8| is_continuation(second) && (first != 0xE0 || second >= 0xA0);
            match *tail {
                [] => (None, 1),
                [second, ..] if !valid_second(second) => (None, 1),
                [_] => (None, 2),
                [_, third, ..] if !is_continuation(third) => (None, 2),
                [second, third, ..] => {
                    let code = u32::from(first & 0x0F) << 12
                        | u32::from(second & 0x3F) << 6
                        | u32::from(third & 0x3F);
                    (char::from_u32(code), 3)
                }
            }
        }
        0xF0..=0xF4 => {
            let valid_second = |second: u8| match first {
                0xF0 => (0x90..=0xBF).contains(&second),
                0xF4 => (0x80..=0x8F).contains(&second),
                _ => is_continuation(second),
            };
            match *tail {
                [] => (None, 1),
                [second, ..] if !valid_second(second) => (None, 1),
                [_] => (None, 2),
                [_, third, ..] if !is_continuation(third) => (None, 2),
                [_, _] => (None, 3),
                [_, _, fourth, ..] if !is_continuation(fourth) => (None, 3),
                [second, third, fourth, ..] => {
                    let code = u32::from(first & 0x07) << 18
                        | u32::from(second & 0x3F) << 12
                        | u32::from(third & 0x3F) << 6
                        | u32::from(fourth & 0x3F);
                    (char::from_u32(code), 4)
                }
            }
        }
        _ => (None, 1),
    }
}

/// UTF-16BE without a byte order mark.
pub fn decode_utf16be(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() / 2);
    let mut rest = bytes;
    while !rest.is_empty() {
        let (decoded, length) = next_utf16_char(rest);
        text.push(decoded.unwrap_or(char::REPLACEMENT_CHARACTER));
        rest = rest.get(length..).unwrap_or_default();
    }
    text
}

fn next_utf16_char(bytes: &[u8]) -> (Option<char>, usize) {
    let &[high, low, ref tail @ ..] = bytes else {
        return (None, bytes.len());
    };
    let unit = u16::from_be_bytes([high, low]);
    match unit {
        // a byte-swapped mark is an error in the JDK decoder
        0xFFFE => (None, 2),
        0xD800..=0xDBFF => match *tail {
            [high, low, ..] => {
                let second = u16::from_be_bytes([high, low]);
                (
                    char::decode_utf16([unit, second])
                        .next()
                        .and_then(Result::ok),
                    4,
                )
            }
            _ => (None, bytes.len()),
        },
        _ => (char::from_u32(u32::from(unit)), 2),
    }
}
