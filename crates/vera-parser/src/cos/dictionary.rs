// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/COSDictionary.java,
// cos/COSEmbeddedFileDict.java

use super::{CosArray, CosObject, CosString, CosType, CosValue, Name};
use crate::java::{self, JavaHashMap};

/// Entries iterate in the order of `java.util.HashMap`, which is visible in
/// validation contexts.
#[derive(Debug, Clone, Default)]
pub struct CosDictionary {
    pub(crate) entries: JavaHashMap<Name, CosObject>,
}

impl CosDictionary {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `getEntrySet()`: values as written in the file, references are not
    /// resolved.
    pub fn iter(&self) -> java::Iter<'_, Name, CosObject> {
        self.entries.iter()
    }

    /// `getKeySet()`
    pub fn key_set(&self) -> impl Iterator<Item = &Name> {
        self.entries.keys()
    }

    /// `getValues()`
    pub fn values(&self) -> impl Iterator<Item = &CosObject> {
        self.entries.values()
    }

    pub(super) fn entry(&self, key: impl AsRef<[u8]>) -> Option<&CosObject> {
        self.entries.get(key.as_ref())
    }

    /// `knownKey`: also true if the value refers to a missing object.
    pub fn known_key(&self, key: impl AsRef<[u8]>) -> bool {
        self.entry(key).is_some()
    }

    /// `getKey`: empty for an unknown key.
    pub fn key(&self, key: impl AsRef<[u8]>) -> CosObject {
        self.entry(key).cloned().unwrap_or_default()
    }

    pub fn boolean_key(&self, key: impl AsRef<[u8]>) -> Option<bool> {
        self.entry(key)?.boolean()
    }

    pub fn integer_key(&self, key: impl AsRef<[u8]>) -> Option<i64> {
        self.entry(key)?.integer()
    }

    pub fn real_key(&self, key: impl AsRef<[u8]>) -> Option<f64> {
        self.entry(key)?.real()
    }

    /// `getStringKey`: a name is not a string here, unlike in `getString`.
    pub fn string_key(&self, key: impl AsRef<[u8]>) -> Option<String> {
        let value = self.entry(key)?.resolved();
        if value.direct_type() == CosType::Name {
            None
        } else {
            value.string()
        }
    }

    pub fn name_key(&self, key: impl AsRef<[u8]>) -> Option<Name> {
        self.entry(key)?.name()
    }

    pub fn name_key_string_value(&self, key: impl AsRef<[u8]>) -> Option<String> {
        self.name_key(key).map(|name| name.value())
    }

    pub fn name_key_unicode_value(&self, key: impl AsRef<[u8]>) -> Option<String> {
        self.name_key(key).map(|name| name.unicode_value())
    }

    /// `setKey`: an empty value or `null` removes the key.
    pub fn set_key(&mut self, key: impl Into<Name>, value: impl Into<CosObject>) {
        let value = value.into();
        if matches!(value.value, CosValue::Empty | CosValue::Null) {
            self.entries.remove(&key.into());
        } else {
            self.entries.insert(key.into(), value);
        }
    }

    pub fn set_boolean_key(&mut self, key: impl Into<Name>, value: bool) {
        self.set_key(key, value);
    }

    pub fn set_integer_key(&mut self, key: impl Into<Name>, value: i64) {
        self.set_key(key, value);
    }

    pub fn set_real_key(&mut self, key: impl Into<Name>, value: f64) {
        self.set_key(key, value);
    }

    pub fn set_string_key(&mut self, key: impl Into<Name>, value: &str) {
        self.set_key(key, CosString::from_text(value));
    }

    pub fn set_name_key(&mut self, key: impl Into<Name>, value: impl Into<Name>) {
        self.set_key(key, value.into());
    }

    pub fn set_array_key(&mut self, key: impl Into<Name>, items: Vec<CosObject>) {
        self.set_key(key, CosArray::new(items));
    }

    pub fn remove_key(&mut self, key: impl AsRef<[u8]>) {
        self.entries.remove(key.as_ref());
    }

    /// `COSEmbeddedFileDict.getEmbeddedFileStreams()` for the value of `EF` in
    /// a file specification.
    pub fn embedded_file_streams(&self) -> Vec<CosObject> {
        ["F", "UF", "DOS", "Mac", "Unix"]
            .into_iter()
            .map(|key| self.key(key).direct_base())
            .filter(|value| value.direct_type() == CosType::Stream)
            .collect()
    }
}

impl<'a> IntoIterator for &'a CosDictionary {
    type Item = (&'a Name, &'a CosObject);
    type IntoIter = java::Iter<'a, Name, CosObject>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
