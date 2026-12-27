// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::borrow::Cow;

use super::XmlError;
use super::chars::XmlVersion;
use super::charsets::{ASCII, LATIN1, SINGLE_BYTE, UNSUPPORTED, XML_1_1_NAMES};
use super::reader::declared_encoding;
use crate::byte_buffer::Encoding;
use crate::error::XmpError;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ByteOrder {
    Big,
    Little,
}

impl ByteOrder {
    fn read_u16(self, bytes: [u8; 2]) -> u16 {
        match self {
            ByteOrder::Big => u16::from_be_bytes(bytes),
            ByteOrder::Little => u16::from_le_bytes(bytes),
        }
    }

    fn read_u32(self, bytes: [u8; 4]) -> u32 {
        match self {
            ByteOrder::Big => u32::from_be_bytes(bytes),
            ByteOrder::Little => u32::from_le_bytes(bytes),
        }
    }
}

/// Decodes a document from its first bytes and the encoding its XML declaration names.
/// The returned name describes the first bytes only, even if the declaration names another
/// encoding.
pub(super) fn decode_document(bytes: &[u8]) -> Result<(Cow<'_, str>, &'static str), XmlError> {
    match bytes {
        [0xFE, 0xFF, rest @ ..] => Ok((decode_utf16_document(rest, ByteOrder::Big)?, "UTF-16BE")),
        [0xFF, 0xFE, rest @ ..] => {
            Ok((decode_utf16_document(rest, ByteOrder::Little)?, "UTF-16LE"))
        }
        [0x00, 0x3C, 0x00, 0x3F, ..] => {
            Ok((decode_utf16_document(bytes, ByteOrder::Big)?, "UTF-16BE"))
        }
        [0x3C, 0x00, 0x3F, 0x00, ..] => {
            Ok((decode_utf16_document(bytes, ByteOrder::Little)?, "UTF-16LE"))
        }
        [0x00, 0x00, 0x00, 0x3C, ..] => Ok((
            decode_ucs4_document(bytes, ByteOrder::Big)?,
            "ISO-10646-UCS-4",
        )),
        [0x3C, 0x00, 0x00, 0x00, ..] => Ok((
            decode_ucs4_document(bytes, ByteOrder::Little)?,
            "ISO-10646-UCS-4",
        )),
        [0x00, 0x00, 0x3C, 0x00, ..] | [0x00, 0x3C, 0x00, 0x00, ..] => Err(XmlError::Malformed),
        // "<?xm" in EBCDIC, the runtime of the reference container has no EBCDIC charset
        [0x4C, 0x6F, 0xA7, 0x94, ..] => Err(XmlError::Malformed),
        [0xEF, 0xBB, 0xBF, rest @ ..] => Ok((decode_ascii_based_document(rest)?, "UTF-8")),
        _ => Ok((decode_ascii_based_document(bytes)?, "UTF-8")),
    }
}

fn unsupported() -> XmlError {
    XmlError::Refused(XmpError::UnsupportedEncoding)
}

fn is_one_of(name: &str, names: &[&str]) -> bool {
    names
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(name))
}

fn decode_ascii_based_document(bytes: &[u8]) -> Result<Cow<'_, str>, XmlError> {
    let (valid, is_utf8) = match std::str::from_utf8(bytes) {
        Ok(text) => (text, true),
        Err(error) => {
            let valid = bytes.get(..error.valid_up_to()).unwrap_or_default();
            (std::str::from_utf8(valid).unwrap_or_default(), false)
        }
    };
    let (version, declared) = declared_encoding(valid);
    let name = match declared {
        Some(name) if !name.eq_ignore_ascii_case("UTF-8") => name,
        _ if is_utf8 => return Ok(Cow::Borrowed(valid)),
        _ => return Err(XmlError::Malformed),
    };
    if version == XmlVersion::V1_1 && !is_one_of(name, XML_1_1_NAMES) {
        return Err(XmlError::Malformed);
    }
    if is_one_of(name, ASCII) {
        return if bytes.is_ascii() {
            Ok(Cow::Borrowed(valid))
        } else {
            Err(XmlError::Malformed)
        };
    }
    if is_one_of(name, LATIN1) {
        return Ok(Cow::Owned(
            bytes.iter().map(|&byte| char::from(byte)).collect(),
        ));
    }
    if is_one_of(name, &["utf8", "unicode-1-1-utf-8"]) {
        return Ok(Cow::Owned(decode_utf8_with_replacement(bytes)));
    }
    if let Some(charset) = SINGLE_BYTE
        .iter()
        .find(|charset| is_one_of(name, charset.names))
    {
        let upper_half: Vec<char> = charset.upper_half.chars().collect();
        return Ok(Cow::Owned(
            bytes
                .iter()
                .map(|&byte| match byte.checked_sub(0x80) {
                    None => char::from(byte),
                    Some(index) => upper_half
                        .get(usize::from(index))
                        .copied()
                        .unwrap_or('\u{FFFD}'),
                })
                .collect(),
        ));
    }
    Err(if is_one_of(name, UNSUPPORTED) {
        unsupported()
    } else {
        XmlError::Malformed
    })
}

/// Charset names of Java, which the JDK knows in XML 1.0 documents only.
const UTF_16_BE_NAMES: &[&str] = &[
    "unicode",
    "unicodebig",
    "unicodebigunmarked",
    "utf16",
    "utf_16",
    "utf_16be",
    "x-utf-16be",
];
const UTF_16_LE_NAMES: &[&str] = &[
    "unicodelittle",
    "unicodelittleunmarked",
    "utf_16le",
    "x-utf-16le",
    "x-utf-16le-bom",
];
const UTF_32_BE_NAMES: &[&str] = &[
    "utf-32",
    "utf-32be",
    "utf-32be-bom",
    "utf32",
    "utf_32",
    "utf_32be",
    "utf_32be_bom",
    "x-utf-32be",
    "x-utf-32be-bom",
];
const UTF_32_LE_NAMES: &[&str] = &[
    "utf-32le",
    "utf-32le-bom",
    "utf_32le",
    "utf_32le_bom",
    "x-utf-32le",
    "x-utf-32le-bom",
];

fn decode_utf16_document(bytes: &[u8], order: ByteOrder) -> Result<Cow<'static, str>, XmlError> {
    let (own_name, java_names) = match order {
        ByteOrder::Big => ("UTF-16BE", UTF_16_BE_NAMES),
        ByteOrder::Little => ("UTF-16LE", UTF_16_LE_NAMES),
    };
    let text = decode_utf16_with_replacement(bytes, order);
    match declared_encoding(&text) {
        (XmlVersion::V1_0, Some(name)) if is_one_of(name, java_names) => {
            return Ok(Cow::Owned(text));
        }
        (_, Some(name)) if !is_one_of(name, &["UTF-16", "ISO-10646-UCS-2", own_name]) => {
            return Err(XmlError::Malformed);
        }
        _ => {}
    }
    // For a declared UCS-2 the JDK sometimes accepts an odd last byte, depending on the
    // position of the byte in its read buffer. Here it is always an error.
    let (pairs, []) = bytes.as_chunks::<2>() else {
        return Err(XmlError::Malformed);
    };
    utf16_to_string(pairs.iter().map(|&pair| order.read_u16(pair)))
        .map(Cow::Owned)
        .ok_or(XmlError::Malformed)
}

/// The parser of the JDK keeps only the lower 16 bits of a UCS-4 character, unless the
/// document declares UTF-32.
fn decode_ucs4_document(bytes: &[u8], order: ByteOrder) -> Result<Cow<'static, str>, XmlError> {
    let ascii_prefix: String = bytes
        .chunks(4)
        .map_while(|chunk| u8::try_from(order.read_u32(zero_padded(chunk))).ok())
        .take_while(u8::is_ascii)
        .map(char::from)
        .collect();
    let (encoding, java_names) = match order {
        ByteOrder::Big => (Encoding::Utf32Be, UTF_32_BE_NAMES),
        ByteOrder::Little => (Encoding::Utf32Le, UTF_32_LE_NAMES),
    };
    let text = match declared_encoding(&ascii_prefix) {
        (_, None | Some("ISO-10646-UCS-4")) => utf16_to_string(
            bytes
                .chunks(4)
                .map(|chunk| order.read_u32(zero_padded(chunk)) as u16),
        ),
        (XmlVersion::V1_0, Some(name)) if is_one_of(name, java_names) => {
            decode_with_replacement(bytes, encoding)
        }
        _ => None,
    };
    text.map(Cow::Owned).ok_or(XmlError::Malformed)
}

fn zero_padded(chunk: &[u8]) -> [u8; 4] {
    let mut padded = [0; 4];
    for (target, &byte) in padded.iter_mut().zip(chunk) {
        *target = byte;
    }
    padded
}

fn utf16_to_string(units: impl Iterator<Item = u16>) -> Option<String> {
    char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .ok()
}

/// Decodes like a Java `InputStreamReader`, which replaces malformed input with U+FFFD.
/// None if the result has an unpaired surrogate, which no XML document may contain.
pub(crate) fn decode_with_replacement(bytes: &[u8], encoding: Encoding) -> Option<String> {
    match encoding {
        Encoding::Utf8 => Some(decode_utf8_with_replacement(bytes)),
        Encoding::Utf16Be => Some(decode_utf16_with_replacement(bytes, ByteOrder::Big)),
        Encoding::Utf16Le => Some(decode_utf16_with_replacement(bytes, ByteOrder::Little)),
        Encoding::Utf16 => Some(match bytes {
            [0xFF, 0xFE, rest @ ..] => decode_utf16_with_replacement(rest, ByteOrder::Little),
            [0xFE, 0xFF, rest @ ..] => decode_utf16_with_replacement(rest, ByteOrder::Big),
            _ => decode_utf16_with_replacement(bytes, ByteOrder::Big),
        }),
        Encoding::Utf32Be => decode_utf32_with_replacement(
            bytes.strip_prefix(&[0, 0, 0xFE, 0xFF]).unwrap_or(bytes),
            ByteOrder::Big,
        ),
        Encoding::Utf32Le => decode_utf32_with_replacement(
            bytes.strip_prefix(&[0xFF, 0xFE, 0, 0]).unwrap_or(bytes),
            ByteOrder::Little,
        ),
        Encoding::Utf32 => match bytes {
            [0xFF, 0xFE, 0, 0, rest @ ..] => decode_utf32_with_replacement(rest, ByteOrder::Little),
            [0, 0, 0xFE, 0xFF, rest @ ..] => decode_utf32_with_replacement(rest, ByteOrder::Big),
            _ => decode_utf32_with_replacement(bytes, ByteOrder::Big),
        },
    }
}

fn decode_utf8_with_replacement(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len());
    let mut rest = bytes;
    while !rest.is_empty() {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                text.push_str(valid);
                break;
            }
            Err(error) => {
                let (valid, malformed) = rest
                    .split_at_checked(error.valid_up_to())
                    .unwrap_or((rest, &[]));
                text.push_str(std::str::from_utf8(valid).unwrap_or_default());
                text.push('\u{FFFD}');
                let length = match malformed {
                    // Java treats an encoded surrogate as one malformed character
                    [0xED, 0xA0..=0xBF, 0x80..=0xBF, ..] => 3,
                    [0xED, 0xA0..=0xBF, ..] => 2,
                    _ => error.error_len().unwrap_or(malformed.len()),
                };
                rest = malformed.get(length..).unwrap_or_default();
            }
        }
    }
    text
}

/// A high surrogate without a low one makes Java drop the unit after it as well.
fn decode_utf16_with_replacement(bytes: &[u8], order: ByteOrder) -> String {
    let (pairs, rest) = bytes.as_chunks::<2>();
    let mut units = pairs.iter().map(|&pair| order.read_u16(pair));
    let mut text = String::with_capacity(pairs.len());
    let mut has_open_surrogate = false;
    while let Some(unit) = units.next() {
        let decoded = match unit {
            0xD800..=0xDBFF => match units.next() {
                Some(low) => char::decode_utf16([unit, low]).next().and_then(Result::ok),
                None => {
                    has_open_surrogate = true;
                    None
                }
            },
            _ => char::from_u32(u32::from(unit)),
        };
        text.push(decoded.unwrap_or('\u{FFFD}'));
    }
    if !rest.is_empty() && !has_open_surrogate {
        text.push('\u{FFFD}');
    }
    text
}

fn decode_utf32_with_replacement(bytes: &[u8], order: ByteOrder) -> Option<String> {
    let (quads, rest) = bytes.as_chunks::<4>();
    let mut units = Vec::with_capacity(quads.len());
    let mut buffer = [0; 2];
    for &quad in quads {
        let value = order.read_u32(quad);
        match u16::try_from(value) {
            // surrogates pass, two of them in a row form a character
            Ok(unit) => units.push(unit),
            Err(_) => units.extend_from_slice(
                char::from_u32(value)
                    .unwrap_or('\u{FFFD}')
                    .encode_utf16(&mut buffer),
            ),
        }
    }
    if !rest.is_empty() {
        units.push(0xFFFD);
    }
    utf16_to_string(units.into_iter())
}
