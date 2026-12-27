// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/as/ASAtom.java,
// cos/COSName.java

use std::borrow::Borrow;
use std::cmp::Ordering;
use std::fmt;
use std::sync::Arc;

use super::char_table::is_regular;
use crate::java::{JavaHash, decode_latin1, decode_utf8, latin1_hash};

/// Decoded bytes of a PDF name. Java keeps them as an ISO-8859-1 string, so
/// one byte is one char there.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name(Arc<[u8]>);

impl Name {
    pub fn new(bytes: impl Into<Arc<[u8]>>) -> Self {
        Name(bytes.into())
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// `getValue()`: the bytes as ISO-8859-1.
    pub fn value(&self) -> String {
        decode_latin1(&self.0)
    }

    /// `COSName.getUnicodeValue()`: the bytes as UTF-8.
    pub fn unicode_value(&self) -> String {
        decode_utf8(&self.0)
    }
}

/// `ASAtom.toString()`: with the leading slash, unusual bytes as `#XX`.
impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("/")?;
        for &byte in self.as_bytes() {
            if is_regular(byte) && byte != b'#' && byte > 32 && byte < 127 {
                write!(f, "{}", char::from(byte))?;
            } else {
                write!(f, "#{byte:02X}")?;
            }
        }
        Ok(())
    }
}

/// For text up to U+00FF, one byte per char. Other text has no equivalent in
/// a PDF name and is stored as UTF-8.
impl From<&str> for Name {
    fn from(text: &str) -> Self {
        match text
            .chars()
            .map(|c| u8::try_from(c).ok())
            .collect::<Option<Vec<u8>>>()
        {
            Some(bytes) => Name::new(bytes),
            None => Name::new(text.as_bytes()),
        }
    }
}

impl From<&Name> for Name {
    fn from(name: &Name) -> Self {
        name.clone()
    }
}

impl AsRef<[u8]> for Name {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl Borrow<[u8]> for Name {
    fn borrow(&self) -> &[u8] {
        &self.0
    }
}

impl PartialEq<str> for Name {
    fn eq(&self, other: &str) -> bool {
        self.as_bytes()
            .iter()
            .copied()
            .map(char::from)
            .eq(other.chars())
    }
}

impl PartialEq<&str> for Name {
    fn eq(&self, other: &&str) -> bool {
        *self == **other
    }
}

impl JavaHash for Name {
    fn java_hash(&self) -> i32 {
        latin1_hash(&self.0)
    }

    fn java_compare(&self, other: &Self) -> Ordering {
        self.0.cmp(&other.0)
    }
}

/// Bytes of a name.
impl JavaHash for [u8] {
    fn java_hash(&self) -> i32 {
        latin1_hash(self)
    }

    fn java_compare(&self, other: &Self) -> Ordering {
        self.cmp(other)
    }
}
