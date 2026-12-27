// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFCosVisitor.java and the classes for
// values in impl/cos
//! The types of the COS layer.

mod dictionary;
mod document;
mod embedded_file;
mod file_specification;
mod info;
mod stream;

use std::rc::Rc;

use vera_parser::cos::{CosKey, CosObject, CosString, CosType, CosValue, Name};
use vera_parser::java::decode_utf8;

use super::common::{link, unknown_link, unknown_property};
use super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
pub(crate) use dictionary::dictionary;
pub(crate) use document::CosDocument;
pub use embedded_file::EmbeddingDepth;
pub(crate) use stream::stream;

/// `getFromValue(COSBase)`: `None` for an empty object.
pub(crate) fn from_value(value: &CosObject) -> ModelResult<Option<Object>> {
    Ok(Some(match value.value() {
        CosValue::Empty => return Ok(None),
        CosValue::Null => null(),
        CosValue::Boolean(value) => Rc::new(CosBool(*value)),
        CosValue::Integer(_) | CosValue::Real(_) => number(value),
        CosValue::String(string_value) => string(string_value),
        CosValue::Name(value) => name(value),
        CosValue::Array(_) => array(value),
        CosValue::Dictionary(entries) => {
            if entries
                .name_key("Type")
                .is_some_and(|name| name == "Filespec")
            {
                file_specification::file_specification(value)
            } else {
                dictionary(value)
            }
        }
        CosValue::Stream(_) => stream(value)?,
        CosValue::Indirect(reference) => Rc::new(CosIndirect {
            key: reference.key(),
            object: reference.direct(),
        }),
    }))
}

/// `CosInteger` or `CosReal`
pub(crate) fn number(value: &CosObject) -> Object {
    Rc::new(CosNumber {
        is_integer: value.cos_type() == CosType::Integer,
        integer: value.integer().unwrap_or(0),
        real: value.real().unwrap_or(0.0),
    })
}

pub(crate) fn name(name: &Name) -> Object {
    typed_name("CosName", name)
}

pub(crate) fn unicode_name(name: &Name) -> Object {
    typed_name("CosUnicodeName", name)
}

pub(crate) fn rendering_intent(name: &Name) -> Object {
    typed_name("CosRenderingIntent", name)
}

pub(crate) fn blend_mode(name: &Name) -> Object {
    typed_name("CosBM", name)
}

pub(crate) fn inline_image_filter(name: &Name) -> Object {
    typed_name("CosIIFilter", name)
}

pub(crate) fn string(value: &CosString) -> Object {
    typed_string("CosString", value)
}

pub(crate) fn actual_text(value: &CosString) -> Object {
    typed_string("CosActualText", value)
}

pub(crate) fn alt(value: &CosString) -> Object {
    typed_string("CosAlt", value)
}

pub(crate) fn lang(value: &CosString) -> Object {
    typed_string("CosLang", value)
}

pub(crate) fn text_string(value: &CosString) -> Object {
    typed_string("CosTextString", value)
}

/// `array` is no reference.
pub(crate) fn array(array: &CosObject) -> Object {
    typed_array("CosArray", array)
}

/// `array` is no reference.
pub(crate) fn bbox(array: &CosObject) -> Object {
    typed_array("CosBBox", array)
}

pub(crate) fn null() -> Object {
    Rc::new(CosNull)
}

struct CosNull;

impl ModelObject<ValidationContext> for CosNull {
    fn object_type(&self) -> &'static str {
        "CosNull"
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        unknown_property("CosNull", name)
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link("CosNull", name)
    }
}

struct CosBool(bool);

impl ModelObject<ValidationContext> for CosBool {
    fn object_type(&self) -> &'static str {
        "CosBool"
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "value" => Ok(self.0.into()),
            _ => unknown_property("CosBool", name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link("CosBool", name)
    }
}

struct CosNumber {
    is_integer: bool,
    integer: i64,
    real: f64,
}

impl ModelObject<ValidationContext> for CosNumber {
    fn object_type(&self) -> &'static str {
        if self.is_integer {
            "CosInteger"
        } else {
            "CosReal"
        }
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "intValue" => Ok(self.integer.into()),
            "realValue" => Ok(self.real.into()),
            _ => unknown_property(self.object_type(), name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(self.object_type(), name)
    }
}

/// `CosUnicodeName` for a name that is already decoded from UTF-8. Reading its
/// bytes again as ISO-8859-1 replaces what is outside of it.
pub(super) fn decoded_unicode_name(text: &str) -> Object {
    let bytes: Vec<u8> = text
        .chars()
        .map(|c| u8::try_from(c).unwrap_or(b'?'))
        .collect();
    Rc::new(CosName {
        object_type: "CosUnicodeName",
        name: Name::new(bytes),
        internal_representation: text.to_owned(),
    })
}

fn typed_name(object_type: &'static str, name: &Name) -> Object {
    Rc::new(CosName {
        object_type,
        name: name.clone(),
        internal_representation: name.value(),
    })
}

struct CosName {
    object_type: &'static str,
    name: Name,
    internal_representation: String,
}

impl ModelObject<ValidationContext> for CosName {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "internalRepresentation" => Ok(self.internal_representation.clone().into()),
            "isValidUtf8" => Ok(std::str::from_utf8(self.name.as_bytes()).is_ok().into()),
            "unicodeValue" => Ok(self.name.unicode_value().into()),
            _ => unknown_property(self.object_type, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(self.object_type, name)
    }
}

fn typed_string(object_type: &'static str, value: &CosString) -> Object {
    Rc::new(CosStringObject {
        object_type,
        string: value.clone(),
    })
}

struct CosStringObject {
    object_type: &'static str,
    string: CosString,
}

fn is_private_use(character: char) -> bool {
    matches!(
        character,
        '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{FFFFD}' | '\u{100000}'..='\u{10FFFD}'
    )
}

impl ModelObject<ValidationContext> for CosStringObject {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        let string = &self.string;
        match name {
            "value" => Ok(decode_utf8(string.as_bytes()).into()),
            "isHex" => Ok(string.is_hexadecimal().into()),
            "containsOnlyHex" => Ok(string.contains_only_hex().into()),
            "hexCount" => Ok(string.hex_count().into()),
            "containsPUA" => Ok(string.string().contains(is_private_use).into()),
            "unicodeValue" => Ok(string.string().into()),
            _ => unknown_property(self.object_type, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(self.object_type, name)
    }
}

fn typed_array(object_type: &'static str, array: &CosObject) -> Object {
    Rc::new(CosArrayObject {
        object_type,
        array: array.clone(),
    })
}

struct CosArrayObject {
    object_type: &'static str,
    array: CosObject,
}

impl CosArrayObject {
    fn items(&self) -> &[CosObject] {
        self.array.as_array().map_or(&[], |array| array.items())
    }

    /// A reference to a number does not count.
    fn coordinate(&self, index: usize) -> ModelResult<Value> {
        let item = self.items().get(index);
        Ok(item
            .filter(|item| matches!(item.value(), CosValue::Integer(_) | CosValue::Real(_)))
            .and_then(CosObject::real)
            .into())
    }
}

impl ModelObject<ValidationContext> for CosArrayObject {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "size" => Ok((self.items().len() as i64).into()),
            "left" => self.coordinate(0),
            "bottom" => self.coordinate(1),
            "right" => self.coordinate(2),
            "top" => self.coordinate(3),
            _ => unknown_property(self.object_type, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "elements" => {
                let elements = self.items().iter();
                elements
                    .map(from_value)
                    .filter(|item| !matches!(item, Ok(None)))
                    .collect()
            }
            _ => unknown_link(self.object_type, name),
        }
    }
}

struct CosIndirect {
    key: CosKey,
    /// The object behind the key, which can be a reference itself.
    object: CosObject,
}

impl ModelObject<ValidationContext> for CosIndirect {
    fn object_type(&self) -> &'static str {
        "CosIndirect"
    }

    fn id(&self) -> Option<String> {
        Some(format!("{} {}", self.key.number, self.key.generation))
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "spacingCompliesPDFA" => Ok((self.object.is_end_of_object_comply_pdfa()
                && self.object.is_header_format_comply_pdfa()
                && self.object.is_header_of_object_comply_pdfa())
            .into()),
            _ => unknown_property("CosIndirect", name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "directObject" => link(from_value(&self.object)?.unwrap_or_else(null)),
            _ => unknown_link("CosIndirect", name),
        }
    }
}
