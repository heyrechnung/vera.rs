// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/COSString.java

use super::pdf_doc_encoding::decode_pdf_doc;
use crate::java::{decode_utf8, decode_utf16be};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CosString {
    pub(crate) value: Vec<u8>,
    pub(crate) is_hex: bool,
    pub(crate) hex_count: i64,
    pub(crate) contains_only_hex: bool,
}

impl Default for CosString {
    fn default() -> Self {
        CosString::new(Vec::new(), false)
    }
}

impl CosString {
    pub fn new(value: impl Into<Vec<u8>>, is_hex: bool) -> Self {
        CosString {
            value: value.into(),
            is_hex,
            hex_count: 0,
            contains_only_hex: true,
        }
    }

    /// `setString(String)`: one byte per char up to U+00FF, which is not
    /// PDFDocEncoding, otherwise UTF-16BE.
    pub fn from_text(text: &str) -> Self {
        let bytes = text
            .chars()
            .map(|c| u8::try_from(c).ok())
            .collect::<Option<Vec<u8>>>();
        let bytes = bytes.unwrap_or_else(|| {
            let units = std::iter::once(0xFEFF).chain(text.encode_utf16());
            units.flat_map(u16::to_be_bytes).collect()
        });
        CosString::new(bytes, false)
    }

    /// `get()`: the bytes of the string.
    pub fn as_bytes(&self) -> &[u8] {
        &self.value
    }

    pub fn is_hexadecimal(&self) -> bool {
        self.is_hex
    }

    /// Characters between `<` and `>` that are not whitespace.
    pub fn hex_count(&self) -> i64 {
        self.hex_count
    }

    pub fn contains_only_hex(&self) -> bool {
        self.contains_only_hex
    }

    /// `getString()`: text by byte order mark, else PDFDocEncoding.
    /// UTF-16LE is not supported.
    pub fn string(&self) -> String {
        match self.value.as_slice() {
            [0xFE, 0xFF, text @ ..] => decode_utf16be(text),
            [0xEF, 0xBB, 0xBF, text @ ..] => decode_utf8(text),
            bytes => decode_pdf_doc(bytes),
        }
    }

    /// `toString()`
    pub(super) fn to_java_string(&self) -> String {
        if !self.is_hex {
            return self.string();
        }
        let digits: String = self
            .value
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect();
        format!("<{digits}>")
    }
}
