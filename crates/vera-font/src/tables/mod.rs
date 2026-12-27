// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: AdobeGlyphList.java, CharacterCollections.java,
// SymbolSet.java, ZapfDingbats.java, PDType1Font.java, StandardFontMetricsFactory.java

//! Static font data taken from veraPDF.

mod cid_system_info;
mod data;
mod glyph_list;
mod standard_fonts;

pub use cid_system_info::{CidSystemInfo, character_collections};
pub use data::cff::{
    CFF_EXPERT_CHARSET, CFF_EXPERT_ENCODING, CFF_EXPERT_SUBSET_CHARSET, CFF_ISO_ADOBE_CHARSET,
    CFF_STANDARD_ENCODING, CFF_STANDARD_STRINGS,
};
pub use data::encodings::{
    MAC_EXPERT_ENCODING, MAC_ROMAN_ENCODING, STANDARD_ENCODING, WIN_ANSI_ENCODING,
};
pub use data::truetype::MAC_INDEX_TO_GLYPH_NAME;
pub use glyph_list::{AglUnicode, agl_contains, agl_lookup};
pub use standard_fonts::{StandardFont, standard_font};

/// Code of a glyph in the Mac OS Roman encoding used for TrueType (1,0) cmaps.
pub fn mac_os_roman_code(glyph_name: &str) -> Option<u8> {
    let table = data::truetype::MAC_OS_ROMAN_ENCODING;
    let index = table
        .binary_search_by_key(&glyph_name, |entry| entry.0)
        .ok()?;
    table.get(index).map(|entry| entry.1)
}

/// Whether the glyph name belongs to the Symbol character set.
pub fn symbol_set_contains(glyph_name: &str) -> bool {
    data::names::SYMBOL_SET.binary_search(&glyph_name).is_ok()
}

/// Whether the glyph name belongs to the ZapfDingbats character set.
pub fn zapf_dingbats_contains(glyph_name: &str) -> bool {
    data::names::ZAPF_DINGBATS
        .binary_search(&glyph_name)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::data;
    use super::data::{glyph_list, names, truetype};

    #[test]
    fn binary_searched_tables_are_sorted() {
        assert!(glyph_list::ADOBE_GLYPH_LIST.is_sorted_by(|a, b| a.0 < b.0));
        assert!(truetype::MAC_OS_ROMAN_ENCODING.is_sorted_by(|a, b| a.0 < b.0));
        assert!(names::SYMBOL_SET.is_sorted_by(|a, b| a < b));
        assert!(names::ZAPF_DINGBATS.is_sorted_by(|a, b| a < b));
        assert!(data::cid_system_info::CHARACTER_COLLECTIONS.is_sorted_by(|a, b| a.0 < b.0));
    }
}
