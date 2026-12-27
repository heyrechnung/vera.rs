// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! Matchers for the regular expressions of the profiles.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pattern {
    /// `/%PDF-\d\.\d/`
    AnyPdfHeader,
    /// `/^%PDF-1\.[0-7]$/`
    Pdf1Header,
    /// `/^%PDF-2\.[0-9]$/`
    Pdf2Header,
    /// `/^2\.[0-9]$/`
    Pdf2Version,
    /// `/^[a-zA-Z]{1,8}(-[a-zA-Z0-9]{1,8})*$/`
    LanguageTag,
    /// `/^[a-zA-Z]{1,8}(-[a-zA-Z]{1,8})*$/`
    LettersOnlyLanguageTag,
    /// `/^[-\w+\.]+\/[-\w+\.]+$/`
    MediaType,
    /// `/[A-Z]{6}\+/`
    SubsetPrefix,
}

impl Pattern {
    pub fn matches(self, text: &str) -> bool {
        self.find(text).is_some()
    }

    /// Byte offset of the first match.
    pub fn find(self, text: &str) -> Option<usize> {
        let bytes = text.as_bytes();
        match self {
            Pattern::AnyPdfHeader => bytes.windows(8).position(|w| {
                matches!(w, [b'%', b'P', b'D', b'F', b'-', major, b'.', minor]
                    if major.is_ascii_digit() && minor.is_ascii_digit())
            }),
            Pattern::SubsetPrefix => bytes
                .windows(7)
                .position(|w| w[6] == b'+' && w[..6].iter().all(u8::is_ascii_uppercase)),
            _ => self.matches_whole(text).then_some(0),
        }
    }

    fn matches_whole(self, text: &str) -> bool {
        match self {
            Pattern::Pdf1Header => {
                matches!(
                    text.strip_prefix("%PDF-1.").map(str::as_bytes),
                    Some([b'0'..=b'7'])
                )
            }
            Pattern::Pdf2Header => {
                matches!(
                    text.strip_prefix("%PDF-2.").map(str::as_bytes),
                    Some([b'0'..=b'9'])
                )
            }
            Pattern::Pdf2Version => {
                matches!(
                    text.strip_prefix("2.").map(str::as_bytes),
                    Some([b'0'..=b'9'])
                )
            }
            Pattern::LanguageTag => is_language_tag(text, |c| c.is_ascii_alphanumeric()),
            Pattern::LettersOnlyLanguageTag => is_language_tag(text, |c| c.is_ascii_alphabetic()),
            Pattern::MediaType => text.split_once('/').is_some_and(|(kind, subtype)| {
                is_media_type_name(kind) && is_media_type_name(subtype)
            }),
            Pattern::AnyPdfHeader | Pattern::SubsetPrefix => false,
        }
    }
}

fn is_language_tag(text: &str, in_subtag: fn(&u8) -> bool) -> bool {
    text.split('-').enumerate().all(|(index, subtag)| {
        let allowed = if index == 0 {
            |c: &u8| c.is_ascii_alphabetic()
        } else {
            in_subtag
        };
        (1..=8).contains(&subtag.len()) && subtag.as_bytes().iter().all(allowed)
    })
}

fn is_media_type_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'+' | b'.'))
}
