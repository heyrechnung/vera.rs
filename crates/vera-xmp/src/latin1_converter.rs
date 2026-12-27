// =================================================================================================
// ADOBE SYSTEMS INCORPORATED
// Copyright 2006 Adobe Systems Incorporated
// All Rights Reserved
//
// NOTICE:  Adobe permits you to use, modify, and distribute this file in accordance with the terms
// of the Adobe license agreement accompanying it.
// =================================================================================================
//
// The license agreement is in the file LICENSE-ADOBE of this crate.
// Ported from veraPDF-library v1.30.4:
// xmp-core/src/main/java/org/verapdf/xmp/impl/Latin1Converter.java

/// Characters of Windows-1252 for the bytes 0x80 to 0x9F, with a space for undefined bytes.
const CP1252: [char; 32] = [
    '\u{20AC}', ' ', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', ' ', '\u{017D}', ' ', ' ',
    '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}',
    '\u{2122}', '\u{0161}', '\u{203A}', '\u{0153}', ' ', '\u{017E}', '\u{0178}',
];

/// Converts bytes that are not part of a UTF-8 sequence from Windows-1252 to UTF-8.
///
/// Only the length of a sequence is checked, so the result may still be invalid UTF-8.
pub(crate) fn convert(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let [first, following @ ..] = rest {
        let length = match first {
            0xC0.. => first.leading_ones() as usize,
            _ => 1,
        };
        let sequence = rest
            .get(..length)
            .filter(|_| *first >= 0xC0)
            .filter(|sequence| sequence.iter().skip(1).all(|byte| byte & 0xC0 == 0x80));
        if let Some(sequence) = sequence {
            out.extend_from_slice(sequence);
            rest = rest.get(length..).unwrap_or_default();
        } else {
            push_cp1252(&mut out, *first);
            rest = following;
        }
    }
    out
}

fn push_cp1252(out: &mut Vec<u8>, byte: u8) {
    let c = match byte {
        0x80..=0x9F => CP1252.get(usize::from(byte - 0x80)).copied().unwrap_or(' '),
        _ => char::from(byte),
    };
    out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
}
