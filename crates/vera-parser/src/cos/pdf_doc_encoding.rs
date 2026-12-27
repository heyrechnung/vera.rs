// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/tools/PDFDocEncoding.java

const FROM_18: [char; 8] = [
    '\u{02D8}', '\u{02C7}', '\u{02C6}', '\u{02D9}', '\u{02DD}', '\u{02DB}', '\u{02DA}', '\u{02DC}',
];

const FROM_7F: [char; 34] = [
    '\u{FFFD}', '\u{2022}', '\u{2020}', '\u{2021}', '\u{2026}', '\u{2014}', '\u{2013}', '\u{0192}',
    '\u{2044}', '\u{2039}', '\u{203A}', '\u{2212}', '\u{2030}', '\u{201E}', '\u{201C}', '\u{201D}',
    '\u{2018}', '\u{2019}', '\u{201A}', '\u{2122}', '\u{FB01}', '\u{FB02}', '\u{0141}', '\u{0152}',
    '\u{0160}', '\u{0178}', '\u{017D}', '\u{0131}', '\u{0142}', '\u{0153}', '\u{0161}', '\u{017E}',
    '\u{FFFD}', '\u{20AC}',
];

/// `PDFDocEncoding.getStringFromBytes`
pub(super) fn decode_pdf_doc(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| match byte {
            0x18..=0x1F => FROM_18[usize::from(byte - 0x18)],
            0x7F..=0xA0 => FROM_7F[usize::from(byte - 0x7F)],
            _ => char::from(byte),
        })
        .collect()
}
