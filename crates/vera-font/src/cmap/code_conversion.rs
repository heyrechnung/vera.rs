// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Also included by build.rs.

/// Converts the codes of one CMap to the encoding of another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodeConversion {
    None,
    Utf32ToUtf16,
    Utf8ToUtf16,
}

impl CodeConversion {
    #[allow(dead_code)] // not used by build.rs
    pub fn from_id(id: u8) -> Option<Self> {
        [Self::None, Self::Utf32ToUtf16, Self::Utf8ToUtf16]
            .into_iter()
            .find(|conversion| *conversion as u8 == id)
    }

    pub fn convert(self, code: i32) -> Option<i32> {
        let character = match self {
            Self::None => return Some(code),
            Self::Utf32ToUtf16 => char::from_u32(code as u32)?,
            Self::Utf8ToUtf16 => {
                let bytes = code.to_be_bytes();
                let start = bytes.iter().position(|byte| *byte != 0).unwrap_or(3);
                std::str::from_utf8(&bytes[start..]).ok()?.chars().next()?
            }
        };
        let mut units = [0; 2];
        Some(match *character.encode_utf16(&mut units) {
            [high, low] => (u32::from(high) << 16 | u32::from(low)) as i32,
            [unit, ..] => unit.into(),
            [] => return None,
        })
    }
}
