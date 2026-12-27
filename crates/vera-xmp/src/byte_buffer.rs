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
// Ported from veraPDF-library v1.30.4: xmp-core/src/main/java/org/verapdf/xmp/impl/ByteBuffer.java

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Encoding {
    Utf8,
    /// Byte order from the byte order mark.
    Utf16,
    Utf16Be,
    Utf16Le,
    /// Byte order from the byte order mark.
    Utf32,
    Utf32Be,
    Utf32Le,
}

impl Encoding {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf16 => "UTF-16",
            Encoding::Utf16Be => "UTF-16BE",
            Encoding::Utf16Le => "UTF-16LE",
            Encoding::Utf32 => "UTF-32",
            Encoding::Utf32Be => "UTF-32BE",
            Encoding::Utf32Le => "UTF-32LE",
        }
    }

    /// Guesses the encoding of a packet from its first four bytes.
    pub(crate) fn detect(bytes: &[u8]) -> Encoding {
        match bytes {
            [] | [_] => Encoding::Utf8,
            [0, 0, 0xFE, 0xFF, ..] => Encoding::Utf32Be,
            [0, 0, _, _, ..] => Encoding::Utf32,
            [0, ..] => Encoding::Utf16Be,
            [0x01..=0x7F, 0, 0, _, ..] => Encoding::Utf32Le,
            [0x01..=0x7F, 0, ..] => Encoding::Utf16Le,
            [0x01..=0x7F, ..] | [0xEF, ..] => Encoding::Utf8,
            [0xFE, ..] => Encoding::Utf16,
            [_, _, 0, _, ..] => Encoding::Utf32,
            _ => Encoding::Utf16,
        }
    }
}
