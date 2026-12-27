// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! What the object types have in common.

use vera_parser::Error;
use vera_parser::cos::{CosObject, Name};

use super::{Links, ModelError, ModelResult, Object, Value};

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Value::Boolean(value)
    }
}

impl From<i64> for Value {
    fn from(value: i64) -> Self {
        Value::Integer(value)
    }
}

impl From<f64> for Value {
    fn from(value: f64) -> Self {
        Value::Real(value)
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Value::String(value.into())
    }
}

impl From<String> for Value {
    fn from(value: String) -> Self {
        Value::String(value.into())
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        value.map_or(Value::Null, Into::into)
    }
}

pub(super) fn unknown_property<T>(object_type: &str, name: &str) -> ModelResult<T> {
    Err(ModelError::Failed(Error::runtime(format!(
        "{object_type} has no property {name}"
    ))))
}

pub(super) fn unknown_link<T>(object_type: &str, link: &str) -> ModelResult<T> {
    Err(ModelError::Failed(Error::runtime(format!(
        "{object_type} has no link {link}"
    ))))
}

/// A link to nothing or to one object.
pub(super) fn optional_link(object: Option<Object>) -> Links {
    Ok(object.into_iter().map(Some).collect())
}

pub(super) fn link(object: Object) -> Links {
    Ok(vec![Some(object)])
}

pub(super) fn all_links(objects: impl IntoIterator<Item = Object>) -> Links {
    Ok(objects.into_iter().map(Some).collect())
}

/// `GFPDObject.getID()`
pub(super) fn object_id(object: &CosObject, object_type: &str) -> Option<String> {
    object
        .object_key()
        .map(|key| format!("{key} {object_type}"))
}

/// All keys joined by `&`.
pub(super) fn key_names(object: &CosObject) -> Option<String> {
    let keys = object.key_set()?;
    Some(keys.iter().map(Name::value).collect::<Vec<_>>().join("&"))
}

/// `GFPDObject.getentries()`
pub(super) fn entries(object: &CosObject) -> ModelResult<Value> {
    if object.is_empty() {
        return Ok("".into());
    }
    match key_names(object) {
        Some(names) => Ok(names.into()),
        None => Err(Error::runtime("entries of an object that is no dictionary").into()),
    }
}

/// `PDObject.knownKey(ASAtom)`
pub(super) fn knows_key(object: &CosObject, key: &str) -> bool {
    object.known_key(key) == Some(true)
}

/// The value of `to_java_string`, null for an empty object.
pub(super) fn printed(object: &CosObject) -> ModelResult<Value> {
    if object.is_empty() {
        return Ok(Value::Null);
    }
    Ok(object.to_java_string()?.into())
}
