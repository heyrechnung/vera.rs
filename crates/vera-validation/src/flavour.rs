// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/pdfa/flavours/{PDFAFlavour,PDFAFlavours}.java

use std::fmt;

/// Part and conformance level of PDF/A.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Flavour {
    Pdfa1A,
    Pdfa1B,
    Pdfa2A,
    Pdfa2B,
    Pdfa2U,
    Pdfa3A,
    Pdfa3B,
    Pdfa3U,
    Pdfa4,
    Pdfa4E,
    Pdfa4F,
}

/// The ISO standard behind a part of PDF/A.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Specification {
    Iso19005_1,
    Iso19005_2,
    Iso19005_3,
    Iso19005_4,
}

/// The PDF version a part of PDF/A is based on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PdfSpecification {
    PdfReference1_4,
    Iso32000_1_7,
    Iso32000_2_0,
}

impl Flavour {
    pub const ALL: [Flavour; 11] = [
        Flavour::Pdfa1A,
        Flavour::Pdfa1B,
        Flavour::Pdfa2A,
        Flavour::Pdfa2B,
        Flavour::Pdfa2U,
        Flavour::Pdfa3A,
        Flavour::Pdfa3B,
        Flavour::Pdfa3U,
        Flavour::Pdfa4,
        Flavour::Pdfa4E,
        Flavour::Pdfa4F,
    ];

    /// `getId()`, the short name on the command line of veraPDF: `3b`
    pub fn id(self) -> &'static str {
        match self {
            Flavour::Pdfa1A => "1a",
            Flavour::Pdfa1B => "1b",
            Flavour::Pdfa2A => "2a",
            Flavour::Pdfa2B => "2b",
            Flavour::Pdfa2U => "2u",
            Flavour::Pdfa3A => "3a",
            Flavour::Pdfa3B => "3b",
            Flavour::Pdfa3U => "3u",
            Flavour::Pdfa4 => "4",
            Flavour::Pdfa4E => "4e",
            Flavour::Pdfa4F => "4f",
        }
    }

    /// The name in reports and profiles: `PDFA_3_B`
    pub fn report_id(self) -> &'static str {
        match self {
            Flavour::Pdfa1A => "PDFA_1_A",
            Flavour::Pdfa1B => "PDFA_1_B",
            Flavour::Pdfa2A => "PDFA_2_A",
            Flavour::Pdfa2B => "PDFA_2_B",
            Flavour::Pdfa2U => "PDFA_2_U",
            Flavour::Pdfa3A => "PDFA_3_A",
            Flavour::Pdfa3B => "PDFA_3_B",
            Flavour::Pdfa3U => "PDFA_3_U",
            Flavour::Pdfa4 => "PDFA_4",
            Flavour::Pdfa4E => "PDFA_4_E",
            Flavour::Pdfa4F => "PDFA_4_F",
        }
    }

    pub fn specification(self) -> Specification {
        match self {
            Flavour::Pdfa1A | Flavour::Pdfa1B => Specification::Iso19005_1,
            Flavour::Pdfa2A | Flavour::Pdfa2B | Flavour::Pdfa2U => Specification::Iso19005_2,
            Flavour::Pdfa3A | Flavour::Pdfa3B | Flavour::Pdfa3U => Specification::Iso19005_3,
            Flavour::Pdfa4 | Flavour::Pdfa4E | Flavour::Pdfa4F => Specification::Iso19005_4,
        }
    }

    pub fn part(self) -> u8 {
        self.specification().part()
    }

    /// `A`, `B`, `U`, `E` or `F`; PDF/A-4 itself has no level.
    pub fn conformance(self) -> Option<char> {
        self.id().chars().nth(1).map(|c| c.to_ascii_uppercase())
    }

    /// `byFlavourId`, ignoring case.
    pub fn by_id(id: &str) -> Option<Flavour> {
        let id = id.to_lowercase();
        Self::ALL.into_iter().find(|flavour| flavour.id() == id)
    }

    /// The flavour that the simple XMP values `pdfaid:part` and
    /// `pdfaid:conformance` name, as in `GFModelParser.detectPDFAFlavour`.
    pub fn from_identification(part: Option<&str>, conformance: Option<&str>) -> Option<Flavour> {
        let part = parse_integer(part?)?;
        Self::by_id(&format!("{part}{}", conformance.unwrap_or("")))
    }
}

/// `Integer.parseInt`: any Unicode decimal digit counts, white space does not.
fn parse_integer(text: &str) -> Option<i32> {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(digits) => (-1, digits),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    if digits.is_empty() {
        return None;
    }
    let value = digits.chars().try_fold(0i64, |value, c| {
        let value = value * 10 + i64::from(decimal_digit(c)?);
        (value <= i64::from(i32::MAX) + 1).then_some(value)
    })?;
    i32::try_from(sign * value).ok()
}

/// `Character.digit(c, 10)` for characters of the Basic Multilingual Plane;
/// `Integer.parseInt` looks at UTF-16 units and so rejects all others.
fn decimal_digit(c: char) -> Option<u32> {
    const ZEROS: [u32; 37] = [
        0x0030, 0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66,
        0x0CE6, 0x0D66, 0x0DE6, 0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946,
        0x19D0, 0x1A80, 0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0,
        0xA9F0, 0xAA50, 0xABF0, 0xFF10,
    ];
    let code = u32::from(c);
    ZEROS
        .iter()
        .map(|zero| code.wrapping_sub(*zero))
        .find(|digit| *digit < 10)
}

impl Specification {
    pub fn part(self) -> u8 {
        match self {
            Specification::Iso19005_1 => 1,
            Specification::Iso19005_2 => 2,
            Specification::Iso19005_3 => 3,
            Specification::Iso19005_4 => 4,
        }
    }

    /// `getId()`: `ISO 19005-3:2012`
    pub fn id(self) -> &'static str {
        match self {
            Specification::Iso19005_1 => "ISO 19005-1:2005",
            Specification::Iso19005_2 => "ISO 19005-2:2011",
            Specification::Iso19005_3 => "ISO 19005-3:2012",
            Specification::Iso19005_4 => "ISO 19005-4:2020",
        }
    }

    /// The name in reports and profiles: `ISO_19005_3`
    pub fn report_id(self) -> &'static str {
        match self {
            Specification::Iso19005_1 => "ISO_19005_1",
            Specification::Iso19005_2 => "ISO_19005_2",
            Specification::Iso19005_3 => "ISO_19005_3",
            Specification::Iso19005_4 => "ISO_19005_4",
        }
    }

    pub fn pdf_specification(self) -> PdfSpecification {
        match self {
            Specification::Iso19005_1 => PdfSpecification::PdfReference1_4,
            Specification::Iso19005_2 | Specification::Iso19005_3 => PdfSpecification::Iso32000_1_7,
            Specification::Iso19005_4 => PdfSpecification::Iso32000_2_0,
        }
    }
}

/// `PDF/A-3B`
impl fmt::Display for Flavour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PDF/A-{}", self.id().to_uppercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values come from VeraPDFMeta and PDFAFlavour.byFlavourId of the original.
    #[test]
    fn detects_the_flavour_from_the_identification() {
        for (part, conformance, expected) in [
            ("1", Some("b"), Some(Flavour::Pdfa1B)),
            ("3", Some("B"), Some(Flavour::Pdfa3B)),
            ("+02", Some("u"), Some(Flavour::Pdfa2U)),
            ("\u{663}", Some("A"), Some(Flavour::Pdfa3A)),
            ("4", None, Some(Flavour::Pdfa4)),
            ("4", Some(""), Some(Flavour::Pdfa4)),
            ("4", Some("E"), Some(Flavour::Pdfa4E)),
            ("4", Some("f"), Some(Flavour::Pdfa4F)),
            ("1", None, None),
            ("4", Some("B"), None),
            ("3", Some(" B"), None),
            ("5", Some("A"), None),
            (" 1", Some("B"), None),
            ("", Some("B"), None),
            ("-1", Some("B"), None),
            ("4294967297", Some("B"), None),
        ] {
            assert_eq!(
                Flavour::from_identification(Some(part), conformance),
                expected,
                "{part:?} {conformance:?}"
            );
        }
        assert_eq!(Flavour::from_identification(None, Some("B")), None);
    }

    #[test]
    fn names_follow_the_reports() {
        assert_eq!(Flavour::Pdfa3B.report_id(), "PDFA_3_B");
        assert_eq!(Flavour::Pdfa3B.specification().report_id(), "ISO_19005_3");
        assert_eq!(Flavour::Pdfa3B.conformance(), Some('B'));
        assert_eq!(Flavour::Pdfa4.conformance(), None);
        assert_eq!(Flavour::Pdfa4E.to_string(), "PDF/A-4E");
        for flavour in Flavour::ALL {
            assert_eq!(Flavour::by_id(&flavour.id().to_uppercase()), Some(flavour));
        }
    }
}
