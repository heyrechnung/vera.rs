// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: PDType1Font.java, StandardFontMetricsFactory.java,
// PDFontDescriptor.java

use super::data::standard_fonts::STANDARD_FONTS;

/// One of the 14 standard Type 1 fonts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandardFont {
    pub name: &'static str,
    /// `AdobeStandardEncoding` or `FontSpecific`.
    pub encoding_scheme: &'static str,
}

impl StandardFont {
    /// Symbolic flag of the descriptor that replaces a missing one.
    pub fn is_symbolic(&self) -> bool {
        self.encoding_scheme == "FontSpecific"
    }
}

pub fn standard_font(base_font: &str) -> Option<&'static StandardFont> {
    STANDARD_FONTS.iter().find(|font| font.name == base_font)
}
