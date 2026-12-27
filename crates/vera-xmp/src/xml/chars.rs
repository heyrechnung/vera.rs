// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use super::name_ranges::{NAME, NAME_START};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum XmlVersion {
    V1_0,
    V1_1,
}

impl XmlVersion {
    pub(super) fn is_space(self, c: char) -> bool {
        matches!(c, '\t' | '\n' | '\r' | ' ')
            || self == XmlVersion::V1_1 && matches!(c, '\u{85}' | '\u{2028}')
    }

    /// Whether the character may appear literally in the document.
    pub(super) fn is_valid(self, c: char) -> bool {
        match c {
            '\t' | '\n' | '\r' => true,
            '\0'..'\u{20}' | '\u{FFFE}' | '\u{FFFF}' => false,
            '\u{7F}'..='\u{9F}' => self == XmlVersion::V1_0 || c == '\u{85}',
            _ => true,
        }
    }

    /// Whether a character reference may name the character.
    pub(super) fn is_valid_reference(self, c: char) -> bool {
        match self {
            XmlVersion::V1_0 => self.is_valid(c),
            XmlVersion::V1_1 => !matches!(c, '\0' | '\u{FFFE}' | '\u{FFFF}'),
        }
    }

    /// Start of a name without colon.
    pub(super) fn is_name_start(self, c: char) -> bool {
        match self {
            XmlVersion::V1_0 => in_ranges(NAME_START, c),
            XmlVersion::V1_1 => matches!(c,
                'A'..='Z' | '_' | 'a'..='z'
                | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}'
                | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}'
                | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}'
                | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}' | '\u{10000}'..='\u{EFFFF}'),
        }
    }

    /// Any character of a name without colon.
    pub(super) fn is_name(self, c: char) -> bool {
        match self {
            XmlVersion::V1_0 => in_ranges(NAME, c),
            XmlVersion::V1_1 => {
                self.is_name_start(c)
                    || matches!(c,
                        '-' | '.' | '0'..='9' | '\u{B7}'
                        | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
            }
        }
    }
}

fn in_ranges(ranges: &[(u16, u16)], c: char) -> bool {
    let Ok(c) = u16::try_from(u32::from(c)) else {
        return false;
    };
    ranges
        .binary_search_by(|&(first, last)| {
            if last < c {
                std::cmp::Ordering::Less
            } else if first > c {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}
