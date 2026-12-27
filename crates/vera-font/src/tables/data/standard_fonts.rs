// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: StandardFontMetricsFactory.java
// Generated from the classes of veraPDF-parser v1.30.4.

use crate::tables::StandardFont;

#[rustfmt::skip]
pub static STANDARD_FONTS: [StandardFont; 14] = [
    StandardFont { name: "Courier", encoding_scheme: "AdobeStandardEncoding" },
    StandardFont { name: "Courier-Bold", encoding_scheme: "AdobeStandardEncoding" },
    StandardFont { name: "Courier-BoldOblique", encoding_scheme: "AdobeStandardEncoding" },
    StandardFont { name: "Courier-Oblique", encoding_scheme: "AdobeStandardEncoding" },
    StandardFont { name: "Helvetica", encoding_scheme: "AdobeStandardEncoding" },
    StandardFont { name: "Helvetica-Bold", encoding_scheme: "AdobeStandardEncoding" },
    StandardFont { name: "Helvetica-BoldOblique", encoding_scheme: "AdobeStandardEncoding" },
    StandardFont { name: "Helvetica-Oblique", encoding_scheme: "AdobeStandardEncoding" },
    StandardFont { name: "Symbol", encoding_scheme: "FontSpecific" },
    StandardFont { name: "Times-Bold", encoding_scheme: "AdobeStandardEncoding" },
    StandardFont { name: "Times-BoldItalic", encoding_scheme: "AdobeStandardEncoding" },
    StandardFont { name: "Times-Italic", encoding_scheme: "AdobeStandardEncoding" },
    StandardFont { name: "Times-Roman", encoding_scheme: "AdobeStandardEncoding" },
    StandardFont { name: "ZapfDingbats", encoding_scheme: "FontSpecific" },
];
