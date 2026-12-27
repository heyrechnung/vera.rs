// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: AdobeGlyphList.java

use super::data::glyph_list::ADOBE_GLYPH_LIST;

/// Unicode value of a glyph: one code point, optionally followed by diacritics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AglUnicode {
    code_points: &'static [u32],
}

impl AglUnicode {
    pub fn symbol_code(self) -> u32 {
        self.code_points.first().copied().unwrap_or_default()
    }

    pub fn diacritic_codes(self) -> &'static [u32] {
        self.code_points.get(1..).unwrap_or_default()
    }

    pub fn has_diacritic(self) -> bool {
        !self.diacritic_codes().is_empty()
    }

    pub fn unicode_string(self) -> String {
        self.code_points
            .iter()
            .filter_map(|&code| char::from_u32(code))
            .collect()
    }
}

/// Looks up a glyph name. `None` stands for `AdobeGlyphList.empty()`, whose symbol code is -1.
///
/// Only names in the list are known, `uniXXXX` names are not decoded.
pub fn agl_lookup(glyph_name: &str) -> Option<AglUnicode> {
    let index = ADOBE_GLYPH_LIST
        .binary_search_by_key(&glyph_name, |entry| entry.0)
        .ok()?;
    ADOBE_GLYPH_LIST
        .get(index)
        .map(|&(_, code_points)| AglUnicode { code_points })
}

pub fn agl_contains(glyph_name: &str) -> bool {
    agl_lookup(glyph_name).is_some()
}
