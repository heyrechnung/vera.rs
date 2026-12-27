// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: org/verapdf/parser/postscript

//! PostScript interpreter for Type 1 programs and CMaps.

mod operators;
mod parser;

pub use parser::PsParser;

use std::sync::Arc;

use vera_parser::cos::{CosString, Name};

/// An object on the operand stack, in an array or in the user dictionary.
#[derive(Debug, Clone, Default)]
pub enum PsObject {
    /// `new COSObject()`: not an object, or an array item without a value.
    #[default]
    Empty,
    Null,
    /// `n g R` is read as a reference, but there is no document.
    Reference,
    Mark,
    Boolean(bool),
    Integer(i64),
    Real(f64),
    String(Arc<CosString>),
    Name(Name),
    Operator(Name),
    Array(ArrayId),
    Procedure(ArrayId),
    /// The result of `dict`. No operator adds entries.
    Dictionary,
}

/// Arrays are shared objects in PostScript and can contain themselves. They
/// live in the [`PsParser`] that created them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrayId(usize);

impl PsObject {
    pub fn is_number(&self) -> bool {
        matches!(self, PsObject::Integer(_) | PsObject::Real(_))
    }

    /// `getType() == COS_NAME`, which includes operators.
    pub fn is_name(&self) -> bool {
        matches!(self, PsObject::Name(_) | PsObject::Operator(_))
    }

    /// `getInteger()`: the length in bytes for a string.
    pub fn integer(&self) -> Option<i64> {
        match self {
            PsObject::Integer(value) => Some(*value),
            PsObject::Real(value) => Some(*value as i64),
            PsObject::String(string) => Some(string.as_bytes().len() as i64),
            _ => None,
        }
    }

    /// `getReal()` of a number.
    pub fn real(&self) -> Option<f64> {
        match self {
            PsObject::Integer(value) => Some(*value as f64),
            PsObject::Real(value) => Some(*value),
            _ => None,
        }
    }

    /// `getString()` of a string or name.
    pub fn string(&self) -> Option<String> {
        match self {
            PsObject::String(string) => Some(string.string()),
            PsObject::Name(name) | PsObject::Operator(name) => Some(name.value()),
            _ => None,
        }
    }
}
