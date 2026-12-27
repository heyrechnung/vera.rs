// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! XMP metadata as model objects.

mod extension_schema;
mod package;
mod pdfa_identification;
mod property;

pub use package::XmpPackage;

use vera_parser::Error;

use super::{ModelError, ModelResult, Value};
use crate::Flavour;

/// Validation state that knows which flavour the document is checked against.
pub trait FlavourContext {
    fn flavour(&self) -> Flavour;
}

fn string_or_null(text: Option<&str>) -> Value {
    text.map_or(Value::Null, |text| Value::String(text.into()))
}

fn unknown_property<T>(object_type: &str, name: &str) -> ModelResult<T> {
    Err(ModelError::Failed(Error::runtime(format!(
        "{object_type} has no property {name}"
    ))))
}

fn unknown_link<T>(object_type: &str, link: &str) -> ModelResult<T> {
    Err(ModelError::Failed(Error::runtime(format!(
        "{object_type} has no link {link}"
    ))))
}
