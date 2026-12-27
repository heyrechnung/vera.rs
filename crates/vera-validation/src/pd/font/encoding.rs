// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/font/Encoding.java

use std::collections::BTreeMap;

use vera_font::tables::{
    MAC_EXPERT_ENCODING, MAC_ROMAN_ENCODING, STANDARD_ENCODING, WIN_ANSI_ENCODING,
};
use vera_parser::cos::{CosObject, CosType, Name};

const NOTDEF: &str = ".notdef";

/// Maps codes to glyph names.
#[derive(Debug, Default)]
pub struct Encoding {
    /// Empty without a predefined encoding.
    predefined: &'static [&'static str],
    differences: BTreeMap<i32, String>,
}

impl Encoding {
    /// `getEncodingMappingFromCOSObject`: the value of `Encoding`.
    pub fn new(encoding: &CosObject) -> Self {
        match encoding.cos_type() {
            CosType::Name => Encoding {
                predefined: predefined_encoding(encoding.name()),
                differences: BTreeMap::new(),
            },
            CosType::Dictionary => Encoding {
                predefined: predefined_encoding(encoding.name_key("BaseEncoding")),
                differences: differences(encoding),
            },
            _ => Encoding::default(),
        }
    }

    /// The built-in encoding of one of the 14 standard fonts.
    pub fn for_standard_font(encoding_scheme: &str, encoding: &CosObject) -> Self {
        Encoding {
            predefined: match encoding_scheme {
                "AdobeStandardEncoding" => &STANDARD_ENCODING,
                _ => &[],
            },
            differences: differences(encoding),
        }
    }

    pub fn has_predefined_names(&self) -> bool {
        !self.predefined.is_empty()
    }

    /// `None` if the font program has to be asked.
    pub fn name(&self, code: i32) -> Option<&str> {
        let index = usize::try_from(code).ok()?;
        if let Some(name) = self.differences.get(&code) {
            return Some(name);
        }
        if self.predefined.is_empty() {
            return None;
        }
        Some(self.predefined.get(index).unwrap_or(&NOTDEF))
    }
}

fn predefined_encoding(name: Option<Name>) -> &'static [&'static str] {
    match name.as_ref().map(Name::as_bytes) {
        Some(b"MacRomanEncoding") => &MAC_ROMAN_ENCODING,
        Some(b"MacExpertEncoding") => &MAC_EXPERT_ENCODING,
        Some(b"WinAnsiEncoding") => &WIN_ANSI_ENCODING,
        _ => &[],
    }
}

/// `PDFont.getDifferencesFromCosEncoding`
pub(super) fn differences(encoding: &CosObject) -> BTreeMap<i32, String> {
    let mut names = BTreeMap::new();
    let Some(differences) = encoding.key("Differences") else {
        return names;
    };
    let differences = differences.direct_base();
    let mut code = 0i32;
    for item in differences
        .as_array()
        .map_or(&[][..], |array| array.items())
    {
        match item.cos_type() {
            CosType::Integer => code = item.integer().unwrap_or_default() as i32,
            CosType::Name if code != -1 => {
                names.insert(code, item.string().unwrap_or_default());
                code = code.wrapping_add(1);
            }
            _ => {}
        }
    }
    names
}
