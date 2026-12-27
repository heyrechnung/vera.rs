// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/model/tools/xmp/{ValidatorsContainer,
// ValidatorsContainerCreator}.java, org/verapdf/model/tools/xmp/validators/*.java

use std::collections::HashMap;
use std::rc::Rc;

use vera_parser::Error;
use vera_xmp::consts::{NS_PDFA_FIELD, NS_PDFA_TYPE};
use vera_xmp::{PropertyOptions, XmpDateTime, XmpNode};

use super::schema_tables::{COMMON_STRUCT_TYPES, PDFA_2_3_STRUCT_TYPES, StructType};
use super::type_name::{ArrayType, simplified_type, split_array_type};
use super::xpath::{XPathError, check_xpath};
use crate::model::{ModelError, ModelResult};

/// Bounds the time for long type names that many nodes have to match.
const MAX_TYPE_LENGTH: usize = 4096;

/// The types that exist before an extension schema defines its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuiltInTypes {
    /// Without the types that a schema has to define.
    Basic,
    Pdfa1,
    Pdfa2And3,
}

/// Knows value types by name and checks nodes against them.
#[derive(Debug)]
pub(crate) struct ValidatorsContainer {
    origin: Origin,
    custom_types: HashMap<String, CustomType>,
}

#[derive(Debug)]
enum Origin {
    BuiltIn(BuiltInTypes),
    /// `new ValidatorsContainer(container)`. The copied validators still belong to the original,
    /// so that they do not know the types that only the copy has.
    Copy(Rc<ValidatorsContainer>),
}

#[derive(Debug)]
enum CustomType {
    Text,
    Struct {
        namespace_uri: String,
        field_types: HashMap<String, String>,
    },
}

impl ValidatorsContainer {
    pub(crate) fn new(built_in: BuiltInTypes) -> Self {
        ValidatorsContainer {
            origin: Origin::BuiltIn(built_in),
            custom_types: HashMap::new(),
        }
    }

    pub(super) fn copy_of(container: Rc<ValidatorsContainer>) -> Self {
        ValidatorsContainer {
            origin: Origin::Copy(container),
            custom_types: HashMap::new(),
        }
    }

    /// Adds the types of the array pdfaSchema:valueType.
    pub(super) fn register_types(&mut self, value_types: XmpNode<'_>) {
        for value_type in value_types.children() {
            self.register_type(value_type);
        }
    }

    fn register_type(&mut self, value_type: XmpNode<'_>) {
        let mut name = None;
        let mut namespace_uri = None;
        let mut field_types = HashMap::new();
        for child in value_type.children() {
            if child.namespace_uri() != Some(NS_PDFA_TYPE) {
                continue;
            }
            match child.name() {
                "type" => name = Some(child.value()),
                "namespaceURI" => namespace_uri = Some(child.value()),
                "field" if child.options().is_array() => field_types = read_field_types(child),
                _ => {}
            }
        }
        let Some(name) = name else {
            return;
        };
        let custom_type = if field_types.is_empty() {
            CustomType::Text
        } else if let Some(namespace_uri) = namespace_uri {
            CustomType::Struct {
                namespace_uri: namespace_uri.to_owned(),
                field_types,
            }
        } else {
            return;
        };
        self.custom_types.insert(simplified_type(name), custom_type);
    }

    pub(crate) fn is_known_type(&self, type_name: &str) -> bool {
        let simplified = simplified_type(type_name);
        let mut name = simplified.as_str();
        while let Some((_, item_type)) = split_array_type(name) {
            name = item_type;
        }
        self.contains(name)
    }

    fn contains(&self, simplified: &str) -> bool {
        self.custom_types.contains_key(simplified)
            || match &self.origin {
                Origin::Copy(original) => original.contains(simplified),
                Origin::BuiltIn(built_in) => {
                    simple_type(*built_in, simplified).is_some()
                        || struct_type(*built_in, simplified).is_some()
                }
            }
    }

    /// Whether the node has the type. An unknown type has no valid values.
    pub(crate) fn validate(&self, node: XmpNode<'_>, type_name: &str) -> ModelResult<bool> {
        if type_name.len() > MAX_TYPE_LENGTH {
            return Err(Error::Limit("length of an XMP value type").into());
        }
        self.validate_simplified(node, &simplified_type(type_name))
    }

    fn validate_simplified(&self, node: XmpNode<'_>, simplified: &str) -> ModelResult<bool> {
        if simplified == "any" {
            Ok(true)
        } else if let Some((array_type, item_type)) = split_array_type(simplified) {
            self.original().validate_array(node, array_type, item_type)
        } else {
            self.validate_named(node, simplified)
        }
    }

    /// The container that was not created as a copy.
    fn original(&self) -> &ValidatorsContainer {
        let mut container = self;
        while let Origin::Copy(original) = &container.origin {
            container = original;
        }
        container
    }

    fn validate_array(
        &self,
        node: XmpNode<'_>,
        array_type: ArrayType,
        item_type: &str,
    ) -> ModelResult<bool> {
        if !is_array_of_type(node.options(), array_type) {
            return Ok(false);
        }
        let item_type = simplified_type(item_type);
        for item in node.children() {
            if !self.validate_simplified(item, &item_type)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn validate_named(&self, node: XmpNode<'_>, simplified: &str) -> ModelResult<bool> {
        if let Some(custom_type) = self.custom_types.get(simplified) {
            return match custom_type {
                CustomType::Text => Ok(node.options().is_simple()),
                CustomType::Struct {
                    namespace_uri,
                    field_types,
                } => self.validate_struct(node, namespace_uri, |name| {
                    field_types.get(name).map(String::as_str)
                }),
            };
        }
        let built_in = match &self.origin {
            Origin::Copy(original) => return original.validate_named(node, simplified),
            Origin::BuiltIn(built_in) => *built_in,
        };
        if let Some(simple_type) = simple_type(built_in, simplified) {
            return if node.options().is_simple() {
                simple_type.matches(node.value())
            } else {
                Ok(simple_type == SimpleType::LangAlt && is_lang_alt(node))
            };
        }
        match struct_type(built_in, simplified) {
            Some(struct_type) => self.validate_struct(node, struct_type.namespace_uri, |name| {
                let mut fields = struct_type.fields.iter();
                fields.find_map(|&(field, type_name)| (field == name).then_some(type_name))
            }),
            None => Ok(false),
        }
    }

    fn validate_struct<'a>(
        &self,
        node: XmpNode<'_>,
        namespace_uri: &str,
        field_type: impl Fn(&str) -> Option<&'a str>,
    ) -> ModelResult<bool> {
        if !node.options().is_struct() {
            return Ok(false);
        }
        for field in node.children() {
            let Some(type_name) = field_type(field.name()) else {
                return Ok(false);
            };
            if field.namespace_uri() != Some(namespace_uri) || !self.validate(field, type_name)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn read_field_types(fields: XmpNode<'_>) -> HashMap<String, String> {
    let mut field_types = HashMap::new();
    for field in fields.children() {
        let name = last_child_value(field, NS_PDFA_FIELD, "name");
        let value_type = last_child_value(field, NS_PDFA_FIELD, "valueType");
        if let (Some(name), Some(value_type)) = (name, value_type) {
            field_types.insert(name.to_owned(), value_type.to_owned());
        }
    }
    field_types
}

pub(super) fn last_child_value<'a>(
    node: XmpNode<'a>,
    namespace_uri: &str,
    name: &str,
) -> Option<&'a str> {
    node.children()
        .filter(|child| child.namespace_uri() == Some(namespace_uri) && child.name() == name)
        .last()
        .map(XmpNode::value)
}

fn is_array_of_type(options: PropertyOptions, array_type: ArrayType) -> bool {
    match array_type {
        ArrayType::Alt => options.is_array_alternate(),
        ArrayType::Seq => options.is_array_ordered() && !options.is_array_alternate(),
        ArrayType::Bag => is_bag(options),
    }
}

pub(crate) fn is_bag(options: PropertyOptions) -> bool {
    options.is_array() && !options.is_array_ordered() && !options.is_array_alternate()
}

fn is_lang_alt(node: XmpNode<'_>) -> bool {
    let options = node.options();
    options.is_array_alt_text() || (options.is_array_alternate() && node.children().len() == 0)
}

fn struct_type(built_in: BuiltInTypes, simplified: &str) -> Option<&'static StructType> {
    let (common, additional): (&[StructType], &[StructType]) = match built_in {
        BuiltInTypes::Basic => (&[], &[]),
        BuiltInTypes::Pdfa1 => (COMMON_STRUCT_TYPES, &[]),
        BuiltInTypes::Pdfa2And3 => (COMMON_STRUCT_TYPES, PDFA_2_3_STRUCT_TYPES),
    };
    common
        .iter()
        .chain(additional)
        .find(|struct_type| struct_type.name == simplified)
}

/// The types without fields and items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SimpleType {
    /// Any simple node. The original treats URIs and names of any kind the same.
    Text,
    Boolean,
    Integer,
    Real,
    MimeType,
    Date,
    LangAlt,
    XPath,
    GpsCoordinate2004,
    GpsCoordinate2005,
}

fn simple_type(built_in: BuiltInTypes, simplified: &str) -> Option<SimpleType> {
    Some(match simplified {
        "text" | "propername" | "agentname" | "rational" | "renditionclass" | "uri" | "url" => {
            SimpleType::Text
        }
        "boolean" => SimpleType::Boolean,
        "integer" => SimpleType::Integer,
        "real" => SimpleType::Real,
        "mimetype" => SimpleType::MimeType,
        "date" => SimpleType::Date,
        "lang alt" => SimpleType::LangAlt,
        "xpath" => SimpleType::XPath,
        "locale" if built_in != BuiltInTypes::Basic => SimpleType::Text,
        "gpscoordinate" => match built_in {
            BuiltInTypes::Basic => return None,
            BuiltInTypes::Pdfa1 => SimpleType::GpsCoordinate2004,
            BuiltInTypes::Pdfa2And3 => SimpleType::GpsCoordinate2005,
        },
        _ => return None,
    })
}

impl SimpleType {
    fn matches(self, value: &str) -> ModelResult<bool> {
        Ok(match self {
            SimpleType::Text => true,
            SimpleType::Boolean => matches!(value, "True" | "False"),
            SimpleType::Integer => is_digits(without_sign(value)),
            SimpleType::Real => is_real(value),
            SimpleType::MimeType => is_mime_type(value),
            SimpleType::Date => match XmpDateTime::parse(value) {
                Ok(_) => true,
                Err(error) if error.is_xmp_exception() => false,
                Err(_) => return Err(Error::Limit("XMP date").into()),
            },
            SimpleType::LangAlt => false,
            SimpleType::XPath => match check_xpath(value) {
                Ok(()) => true,
                Err(XPathError::Invalid) => false,
                Err(XPathError::Crash) => {
                    return Err(Error::runtime("NullPointerException in XPath.compile").into());
                }
                Err(XPathError::Unknown) => {
                    return Err(ModelError::Unsupported("XPath expression in XMP metadata"));
                }
            },
            SimpleType::GpsCoordinate2004 => is_gps_coordinate_2004(value),
            SimpleType::GpsCoordinate2005 => is_gps_coordinate_2005(value),
        })
    }
}

fn without_sign(value: &str) -> &str {
    value.strip_prefix(['+', '-']).unwrap_or(value)
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// `^[+-]?\d+\.?\d*|[+-]?\d*\.?\d+$`
fn is_real(value: &str) -> bool {
    let number = without_sign(value);
    match number.split_once('.') {
        None => is_digits(number),
        Some(("", decimals)) => is_digits(decimals),
        Some((integer, decimals)) => {
            is_digits(integer) && (decimals.is_empty() || is_digits(decimals))
        }
    }
}

/// `^[-\w+\.]+/[-\w+\.]+$`
fn is_mime_type(value: &str) -> bool {
    let is_name = |name: &str| {
        !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_+.".contains(&byte))
    };
    value
        .split_once('/')
        .is_some_and(|(main_type, subtype)| is_name(main_type) && is_name(subtype))
}

/// `^\d{2},\d{2}[,\.]\d{2}[NSEW]$`
fn is_gps_coordinate_2004(value: &str) -> bool {
    let Some(coordinate) = value.strip_suffix(['N', 'S', 'E', 'W']) else {
        return false;
    };
    coordinate.len() == 8
        && coordinate
            .bytes()
            .enumerate()
            .all(|(index, byte)| match index {
                2 => byte == b',',
                5 => matches!(byte, b',' | b'.'),
                _ => byte.is_ascii_digit(),
            })
}

/// `^\d{1,3},\d{1,2}(,\d{1,2}|\.\d+)[NSEW]$`
fn is_gps_coordinate_2005(value: &str) -> bool {
    let is_short = |text: &str, max: usize| is_digits(text) && text.len() <= max;
    let Some((degrees, rest)) = value
        .strip_suffix(['N', 'S', 'E', 'W'])
        .and_then(|coordinate| coordinate.split_once(','))
    else {
        return false;
    };
    let is_valid_rest = match rest.split_once(',') {
        Some((minutes, seconds)) => is_short(minutes, 2) && is_short(seconds, 2),
        None => rest
            .split_once('.')
            .is_some_and(|(minutes, decimals)| is_short(minutes, 2) && is_digits(decimals)),
    };
    is_short(degrees, 3) && is_valid_rest
}
