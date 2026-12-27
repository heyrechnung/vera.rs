// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/COSObject.java,
// COSBase.java, COSDirect.java, COSObjType.java

use std::borrow::Cow;
use std::fmt;
use std::sync::{Arc, Weak};

use super::{
    CosArray, CosDictionary, CosIndirect, CosKey, CosStream, CosString, FilterFlags, Name,
    ObjectResolver, compare, text,
};
use crate::java::decode_latin1;
use crate::limits::Memory;
use crate::stream::ByteStream;
use crate::{Error, Result};

/// `COSObject`: a value plus what the parser noticed about its surroundings.
///
/// Getters follow references. They return `None` where Java returns null
/// because the value has another type. Setters change this copy only, a
/// reference turns into a changed copy of its target.
#[derive(Clone, Default)]
pub struct CosObject {
    pub(crate) value: CosValue,
    /// `getObjectKey()`: set on top-level objects and on references.
    pub(crate) key: Option<CosKey>,
    pub(crate) spacing: Option<ObjectSpacing>,
}

#[derive(Debug, Clone, Default)]
pub enum CosValue {
    #[default]
    Empty,
    Null,
    Boolean(bool),
    Integer(i64),
    Real(f64),
    String(Arc<CosString>),
    Name(Name),
    Array(Arc<CosArray>),
    Dictionary(Arc<CosDictionary>),
    Stream(Arc<CosStream>),
    Indirect(Arc<CosIndirect>),
}

/// `COSObjType`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CosType {
    Undefined,
    Null,
    Boolean,
    Integer,
    Real,
    String,
    Name,
    Array,
    Dictionary,
    Stream,
}

impl CosType {
    pub fn is_number(self) -> bool {
        matches!(self, CosType::Integer | CosType::Real)
    }

    pub fn is_dictionary_based(self) -> bool {
        matches!(self, CosType::Dictionary | CosType::Stream)
    }
}

/// Whitespace around `n g obj` and `endobj` as required by PDF/A.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectSpacing {
    /// `isHeaderOfObjectComplyPDFA`
    pub header: bool,
    /// `isHeaderFormatComplyPDFA`
    pub header_format: bool,
    /// `isEndOfObjectComplyPDFA`
    pub end: bool,
}

impl CosObject {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn null() -> Self {
        CosValue::Null.into()
    }

    /// A reference `n g R`.
    pub fn reference(key: CosKey, resolver: Weak<dyn ObjectResolver>) -> Self {
        CosValue::Indirect(Arc::new(CosIndirect::new(key, resolver))).into()
    }

    /// `empty()`: false for a reference to a missing object.
    pub fn is_empty(&self) -> bool {
        matches!(self.value, CosValue::Empty)
    }

    pub fn value(&self) -> &CosValue {
        &self.value
    }

    pub fn object_key(&self) -> Option<CosKey> {
        match &self.value {
            CosValue::Empty => None,
            CosValue::Indirect(reference) => Some(reference.key),
            _ => self.key,
        }
    }

    pub fn set_object_key(&mut self, key: CosKey) {
        self.key = Some(key);
    }

    pub fn with_spacing(mut self, spacing: ObjectSpacing) -> Self {
        self.spacing = Some(spacing);
        self
    }

    pub fn is_header_of_object_comply_pdfa(&self) -> bool {
        self.spacing.is_none_or(|spacing| spacing.header)
    }

    pub fn is_header_format_comply_pdfa(&self) -> bool {
        self.spacing.is_none_or(|spacing| spacing.header_format)
    }

    pub fn is_end_of_object_comply_pdfa(&self) -> bool {
        self.spacing.is_none_or(|spacing| spacing.end)
    }

    /// `isIndirect()`: false for an empty object, where Java returns null.
    pub fn is_indirect(&self) -> bool {
        matches!(self.value, CosValue::Indirect(_))
    }

    /// `getKey()`: only set for a reference.
    pub fn reference_key(&self) -> Option<CosKey> {
        match &self.value {
            CosValue::Indirect(reference) => Some(reference.key),
            _ => None,
        }
    }

    /// `getDirect()`: `None` unless this is a reference.
    pub fn direct(&self) -> Option<CosObject> {
        match &self.value {
            CosValue::Indirect(reference) => Some(reference.direct()),
            _ => None,
        }
    }

    /// `getDirectBase()`: the target of a reference, else the object itself.
    pub fn direct_base(&self) -> CosObject {
        self.resolved().into_owned()
    }

    pub(super) fn resolved(&self) -> Cow<'_, CosObject> {
        match &self.value {
            CosValue::Indirect(reference) => Cow::Owned(reference.direct()),
            _ => Cow::Borrowed(self),
        }
    }

    /// `getType()`
    pub fn cos_type(&self) -> CosType {
        self.resolved().direct_type()
    }

    pub(super) fn direct_type(&self) -> CosType {
        match self.value {
            CosValue::Empty | CosValue::Indirect(_) => CosType::Undefined,
            CosValue::Null => CosType::Null,
            CosValue::Boolean(_) => CosType::Boolean,
            CosValue::Integer(_) => CosType::Integer,
            CosValue::Real(_) => CosType::Real,
            CosValue::String(_) => CosType::String,
            CosValue::Name(_) => CosType::Name,
            CosValue::Array(_) => CosType::Array,
            CosValue::Dictionary(_) => CosType::Dictionary,
            CosValue::Stream(_) => CosType::Stream,
        }
    }

    // The `as_` methods do not follow references. Call `direct_base` first.

    pub fn as_string(&self) -> Option<&CosString> {
        match &self.value {
            CosValue::String(string) => Some(string),
            _ => None,
        }
    }

    pub fn as_name(&self) -> Option<&Name> {
        match &self.value {
            CosValue::Name(name) => Some(name),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&CosArray> {
        match &self.value {
            CosValue::Array(array) => Some(array),
            _ => None,
        }
    }

    /// Also the dictionary of a stream, which is a subclass in Java.
    pub fn as_dictionary(&self) -> Option<&CosDictionary> {
        match &self.value {
            CosValue::Dictionary(dictionary) => Some(dictionary),
            CosValue::Stream(stream) => Some(&stream.dictionary),
            _ => None,
        }
    }

    pub fn as_stream(&self) -> Option<&CosStream> {
        match &self.value {
            CosValue::Stream(stream) => Some(stream),
            _ => None,
        }
    }

    pub fn boolean(&self) -> Option<bool> {
        match self.resolved().value {
            CosValue::Boolean(value) => Some(value),
            _ => None,
        }
    }

    /// `getInteger()`: cuts off decimals, a string counts with its length.
    pub fn integer(&self) -> Option<i64> {
        match &self.resolved().value {
            CosValue::Integer(value) => Some(*value),
            CosValue::Real(value) => Some(*value as i64),
            CosValue::String(string) => Some(string.value.len() as i64),
            _ => None,
        }
    }

    /// `getReal()`: a string counts with its length.
    pub fn real(&self) -> Option<f64> {
        match &self.resolved().value {
            CosValue::Integer(value) => Some(*value as f64),
            CosValue::Real(value) => Some(*value),
            CosValue::String(string) => Some(string.value.len() as f64),
            _ => None,
        }
    }

    /// `getString()`: of a string or a name.
    pub fn string(&self) -> Option<String> {
        match &self.resolved().value {
            CosValue::String(string) => Some(string.string()),
            CosValue::Name(name) => Some(decode_latin1(name.as_bytes())),
            _ => None,
        }
    }

    pub fn name(&self) -> Option<Name> {
        self.resolved().as_name().cloned()
    }

    /// `size()` of an array or dictionary.
    pub fn size(&self) -> Option<usize> {
        let object = self.resolved();
        match &object.value {
            CosValue::Array(array) => Some(array.len()),
            _ => object.as_dictionary().map(CosDictionary::len),
        }
    }

    /// `at(int)`: empty past the end of an array.
    pub fn at(&self, index: usize) -> Option<CosObject> {
        let object = self.resolved();
        match &object.value {
            CosValue::Empty => Some(CosObject::empty()),
            CosValue::Array(array) => Some(array.at(index)),
            _ => None,
        }
    }

    fn with_dictionary<T>(&self, read: impl FnOnce(&CosDictionary) -> T) -> Option<T> {
        self.resolved().as_dictionary().map(read)
    }

    pub fn known_key(&self, key: impl AsRef<[u8]>) -> Option<bool> {
        self.with_dictionary(|dictionary| dictionary.known_key(key))
    }

    /// `getKey(ASAtom)`: empty for an unknown key, `None` if this is not a
    /// dictionary.
    pub fn key(&self, key: impl AsRef<[u8]>) -> Option<CosObject> {
        self.with_dictionary(|dictionary| dictionary.key(key))
    }

    pub fn boolean_key(&self, key: impl AsRef<[u8]>) -> Option<bool> {
        self.with_dictionary(|dictionary| dictionary.boolean_key(key))?
    }

    pub fn integer_key(&self, key: impl AsRef<[u8]>) -> Option<i64> {
        self.with_dictionary(|dictionary| dictionary.integer_key(key))?
    }

    pub fn real_key(&self, key: impl AsRef<[u8]>) -> Option<f64> {
        self.with_dictionary(|dictionary| dictionary.real_key(key))?
    }

    /// `getStringKey`: `None` for a name.
    pub fn string_key(&self, key: impl AsRef<[u8]>) -> Option<String> {
        self.with_dictionary(|dictionary| dictionary.string_key(key))?
    }

    pub fn name_key(&self, key: impl AsRef<[u8]>) -> Option<Name> {
        self.with_dictionary(|dictionary| dictionary.name_key(key))?
    }

    pub fn name_key_string_value(&self, key: impl AsRef<[u8]>) -> Option<String> {
        self.with_dictionary(|dictionary| dictionary.name_key_string_value(key))?
    }

    pub fn name_key_unicode_value(&self, key: impl AsRef<[u8]>) -> Option<String> {
        self.with_dictionary(|dictionary| dictionary.name_key_unicode_value(key))?
    }

    /// `getKeySet()`
    pub fn key_set(&self) -> Option<Vec<Name>> {
        self.with_dictionary(|dictionary| dictionary.key_set().cloned().collect())
    }

    /// `getValues()`
    pub fn values(&self) -> Option<Vec<CosObject>> {
        self.with_dictionary(|dictionary| dictionary.values().cloned().collect())
    }

    /// `getData(FilterFlags)` of a stream. For an array see
    /// [`CosObject::data_streams`].
    pub fn data(&self, flags: FilterFlags) -> Result<Option<Box<dyn ByteStream>>> {
        self.resolved()
            .as_stream()
            .map(|stream| stream.data(flags))
            .transpose()
    }

    /// The parts that `COSArray.getData` concatenates: every item that is a
    /// stream.
    pub fn data_streams(&self, flags: FilterFlags) -> Result<Option<Vec<Box<dyn ByteStream>>>> {
        let object = self.resolved();
        let Some(array) = object.as_array() else {
            return Ok(None);
        };
        array
            .items()
            .iter()
            .filter_map(|item| item.data(flags).transpose())
            .collect::<Result<_>>()
            .map(Some)
    }

    pub fn is_stream_keyword_crlf_compliant(&self) -> Option<bool> {
        self.resolved()
            .as_stream()
            .map(CosStream::is_stream_keyword_crlf_compliant)
    }

    pub fn is_endstream_keyword_eol_compliant(&self) -> Option<bool> {
        self.resolved()
            .as_stream()
            .map(CosStream::is_endstream_keyword_eol_compliant)
    }

    pub fn real_stream_size(&self) -> Option<i64> {
        self.resolved().as_stream().map(CosStream::real_stream_size)
    }

    /// Like `==` on two `COSBase` in Java. Always false for null, booleans,
    /// numbers and names, which have no identity here.
    pub fn same_object(&self, other: &CosObject) -> bool {
        self.address()
            .is_some_and(|address| other.address() == Some(address))
    }

    pub(super) fn address(&self) -> Option<usize> {
        Some(match &self.value {
            CosValue::String(string) => Arc::as_ptr(string).addr(),
            CosValue::Array(array) => Arc::as_ptr(array).addr(),
            CosValue::Dictionary(dictionary) => Arc::as_ptr(dictionary).addr(),
            CosValue::Stream(stream) => Arc::as_ptr(stream).addr(),
            CosValue::Indirect(reference) => Arc::as_ptr(reference).addr(),
            _ => return None,
        })
    }

    /// `equals(Object)`: compares deeply. Behind a dictionary key a reference
    /// never equals a direct object, in an array it can. Fails where Java
    /// throws a `NullPointerException` because an array refers to a missing
    /// object.
    pub fn equals(&self, other: &CosObject) -> Result<bool> {
        compare::deep_equals(self, other)
    }

    /// Memory from the budget of the document, if this is a reference. Only
    /// references can lead to more objects than the file contains.
    pub fn memory(&self) -> Option<Memory> {
        match &self.value {
            CosValue::Indirect(reference) => reference.memory(),
            _ => None,
        }
    }

    /// `toString()`, `None` where Java returns null.
    pub fn to_java_string(&self) -> Result<Option<String>> {
        text::to_java_string(self)
    }

    /// Replaces a reference by a copy of its target that keeps the key.
    fn detach(&mut self) {
        if let CosValue::Indirect(reference) = &self.value {
            let key = reference.key;
            let target = reference.direct();
            self.value = target.value;
            self.key = Some(key);
        }
    }

    fn dictionary_mut(&mut self) -> &mut CosDictionary {
        self.detach();
        if self.as_dictionary().is_none() {
            self.value = CosDictionary::new().into();
        }
        match &mut self.value {
            CosValue::Stream(stream) => &mut Arc::make_mut(stream).dictionary,
            CosValue::Dictionary(dictionary) => Arc::make_mut(dictionary),
            _ => unreachable!("replaced by a dictionary above"),
        }
    }

    /// `setKey(ASAtom, COSObject)`: turns any other type into a dictionary.
    pub fn set_key(&mut self, key: impl Into<Name>, value: impl Into<CosObject>) {
        self.dictionary_mut().set_key(key, value);
    }

    pub fn set_boolean_key(&mut self, key: impl Into<Name>, value: bool) {
        self.dictionary_mut().set_boolean_key(key, value);
    }

    /// `setIntegerKey`: a value that becomes a dictionary here gets a real,
    /// because Java picks the constructor with `double`.
    pub fn set_integer_key(&mut self, key: impl Into<Name>, value: i64) {
        let was_dictionary = self.cos_type().is_dictionary_based();
        let dictionary = self.dictionary_mut();
        if was_dictionary {
            dictionary.set_integer_key(key, value);
        } else {
            dictionary.set_real_key(key, value as f64);
        }
    }

    pub fn set_real_key(&mut self, key: impl Into<Name>, value: f64) {
        self.dictionary_mut().set_real_key(key, value);
    }

    pub fn set_string_key(&mut self, key: impl Into<Name>, value: &str) {
        self.dictionary_mut().set_string_key(key, value);
    }

    pub fn set_name_key(&mut self, key: impl Into<Name>, value: impl Into<Name>) {
        self.dictionary_mut().set_name_key(key, value);
    }

    pub fn set_array_key(&mut self, key: impl Into<Name>, items: Vec<CosObject>) {
        self.dictionary_mut().set_array_key(key, items);
    }

    /// `removeKey`: nothing happens for other types.
    pub fn remove_key(&mut self, key: impl AsRef<[u8]>) {
        if self.known_key(key.as_ref()) == Some(true) {
            self.dictionary_mut().remove_key(key);
        }
    }

    fn array_mut(&mut self) -> Option<&mut CosArray> {
        self.detach();
        match &mut self.value {
            CosValue::Array(array) => Some(Arc::make_mut(array)),
            _ => None,
        }
    }

    /// `add(COSObject)`: an error unless this is an array.
    pub fn add(&mut self, value: CosObject) -> Result<()> {
        match self.array_mut() {
            Some(array) => {
                array.add(value);
                Ok(())
            }
            None => Err(Error::runtime("Index: 1, Size: 0")),
        }
    }

    /// `insert(int, COSObject)`: turns any other type into an array.
    pub fn insert(&mut self, index: usize, value: CosObject) -> Result<()> {
        if let Some(array) = self.array_mut() {
            return array.insert(index, value);
        }
        let mut array = CosArray::default();
        array.insert(index, value)?;
        self.value = array.into();
        Ok(())
    }
}

impl fmt::Debug for CosObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.value.fmt(f)
    }
}

impl From<CosValue> for CosObject {
    fn from(value: CosValue) -> Self {
        CosObject {
            value,
            key: None,
            spacing: None,
        }
    }
}

macro_rules! value_from {
    ($($source:ty => $variant:ident $(($wrap:path))?),* $(,)?) => {$(
        impl From<$source> for CosValue {
            fn from(value: $source) -> Self {
                CosValue::$variant($($wrap)?(value))
            }
        }

        impl From<$source> for CosObject {
            fn from(value: $source) -> Self {
                CosValue::from(value).into()
            }
        }
    )*};
}

value_from! {
    bool => Boolean,
    i64 => Integer,
    f64 => Real,
    Name => Name,
    CosString => String(Arc::new),
    CosArray => Array(Arc::new),
    CosDictionary => Dictionary(Arc::new),
    CosStream => Stream(Arc::new),
}
