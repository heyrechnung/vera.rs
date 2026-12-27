// Copyright (c) 2015-2026, veraPDF Consortium.
// All rights reserved.
//
// SPDX-License-Identifier: BSD-3-Clause
//
// Redistribution and use are permitted under the BSD 3-Clause License.
// The license terms and disclaimer are in the file LICENSE-ADOBE of this crate.
// Ported from veraPDF-library v1.30.4:
// xmp-core/src/main/java/org/verapdf/xmp/impl/VeraPDFMeta.java,
// xmp-core/src/main/java/org/verapdf/xmp/impl/VeraPDFXMPNode.java

use std::collections::BTreeSet;

use crate::consts::{
    NS_DC, NS_PDF, NS_PDFA_EXTENSION, NS_PDFA_ID, NS_PDFUA_ID, NS_XMP, X_DEFAULT, XML_LANG,
};
use crate::date_time::XmpDateTime;
use crate::error::{XmpError, XmpErrorCode};
use crate::limits::XmpLimits;
use crate::meta_parser::{self, ParsedPacket};
use crate::namespace_registry::NamespaceRegistry;
use crate::property_options::PropertyOptions;
use crate::xmp_node::{XmpNodeData, XmpNodeId, XmpTree};

const NS_PDFA_DECLARATIONS: &str = "http://pdfa.org/declarations/";

/// First characters of the decimal digits in the Basic Multilingual Plane, Unicode 14.
const DIGIT_ZEROS: [u32; 37] = [
    0x0030, 0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66, 0x0CE6,
    0x0D66, 0x0DE6, 0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80,
    0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0,
    0xFF10,
];

/// The content of an XMP packet.
#[derive(Debug)]
pub struct XmpMeta {
    tree: XmpTree,
    properties: Vec<XmpNodeId>,
    extension_schemas: Option<XmpNodeId>,
    packet_header: Option<String>,
    actual_encoding: Option<&'static str>,
}

impl XmpMeta {
    /// Reads a packet. A packet without rdf:RDF is valid and empty.
    ///
    /// All packets of a document share a registry. It keeps new namespaces even if the packet
    /// turns out to be invalid.
    pub fn parse(
        bytes: &[u8],
        registry: &mut NamespaceRegistry,
        limits: &XmpLimits,
    ) -> Result<XmpMeta, XmpError> {
        let ParsedPacket {
            tree,
            packet_header,
            actual_encoding,
        } = meta_parser::parse(bytes, registry, limits)?;
        let mut properties = Vec::new();
        let mut extension_schemas = None;
        for &schema in &tree.schemas {
            for &property in &tree.node(schema).children {
                if is_named(tree.node(property), NS_PDFA_EXTENSION, "schemas") {
                    extension_schemas = Some(property);
                } else {
                    properties.push(property);
                }
            }
        }
        Ok(XmpMeta {
            tree,
            properties,
            extension_schemas,
            packet_header,
            actual_encoding,
        })
    }

    fn view(&self, id: XmpNodeId) -> XmpNode<'_> {
        XmpNode {
            tree: &self.tree,
            id,
            data: self.tree.node(id),
        }
    }

    /// Returns a node by the id it had in this packet.
    pub fn node(&self, id: XmpNodeId) -> Option<XmpNode<'_>> {
        self.tree.get(id).map(|data| XmpNode {
            tree: &self.tree,
            id,
            data,
        })
    }

    /// All properties except pdfaExtension:schemas, grouped by namespace.
    pub fn properties(&self) -> impl ExactSizeIterator<Item = XmpNode<'_>> {
        self.properties.iter().map(|&id| self.view(id))
    }

    pub fn property(&self, namespace_uri: &str, name: &str) -> Option<XmpNode<'_>> {
        self.properties()
            .find(|node| is_named(node.data, namespace_uri, name))
    }

    pub fn contains_properties_from_namespace(&self, namespace_uri: &str) -> bool {
        self.properties()
            .any(|node| node.namespace_uri() == Some(namespace_uri))
    }

    /// The property pdfaExtension:schemas.
    pub fn extension_schemas_node(&self) -> Option<XmpNode<'_>> {
        self.extension_schemas.map(|id| self.view(id))
    }

    /// The value of rdf:about.
    pub fn about(&self) -> Option<&str> {
        self.tree.about.as_deref()
    }

    /// The content of the last xpacket processing instruction before rdf:RDF.
    pub fn packet_header(&self) -> Option<&str> {
        self.packet_header.as_deref()
    }

    /// The encoding guessed from the first bytes. A different encoding in the XML declaration
    /// is used for reading, but not returned here.
    pub fn actual_encoding(&self) -> Option<&str> {
        self.actual_encoding
    }

    fn simple_text_property(
        &self,
        namespace_uri: &str,
        name: &str,
    ) -> Result<Option<&str>, XmpError> {
        match self.property(namespace_uri, name) {
            None => Ok(None),
            Some(node) if node.options().is_simple() => Ok(Some(node.data.value.as_str())),
            Some(_) => Err(XmpError::new(
                XmpErrorCode::BadValue,
                "Required property is not simple",
            )),
        }
    }

    fn integer_property(&self, namespace_uri: &str, name: &str) -> Result<Option<i32>, XmpError> {
        self.simple_text_property(namespace_uri, name)?
            .map(|text| {
                parse_java_int(text).ok_or_else(|| {
                    XmpError::new(
                        XmpErrorCode::BadValue,
                        "Property contains not integer value",
                    )
                })
            })
            .transpose()
    }

    /// pdfaid:part as text.
    pub fn pdfa_identification_part_text(&self) -> Result<Option<&str>, XmpError> {
        self.simple_text_property(NS_PDFA_ID, "part")
    }

    /// pdfaid:part as `Integer.parseInt` reads it.
    pub fn pdfa_identification_part(&self) -> Result<Option<i32>, XmpError> {
        self.integer_property(NS_PDFA_ID, "part")
    }

    pub fn pdfa_identification_conformance(&self) -> Result<Option<&str>, XmpError> {
        self.simple_text_property(NS_PDFA_ID, "conformance")
    }

    pub fn pdfa_revision_year(&self) -> Result<Option<&str>, XmpError> {
        self.simple_text_property(NS_PDFA_ID, "rev")
    }

    pub fn pdfua_identification_part(&self) -> Result<Option<i32>, XmpError> {
        self.integer_property(NS_PDFUA_ID, "part")
    }

    /// The values of conformsTo in all PDF declarations.
    pub fn declarations(&self) -> BTreeSet<&str> {
        self.property(NS_PDFA_DECLARATIONS, "declarations")
            .into_iter()
            .flat_map(|property| property.children())
            .flat_map(|declaration| declaration.children())
            .filter(|node| node.name() == "conformsTo")
            .map(|node| node.data.value.as_str())
            .collect()
    }

    pub fn title(&self) -> Result<Option<&str>, XmpError> {
        self.default_alt_text("title")
    }

    pub fn description(&self) -> Result<Option<&str>, XmpError> {
        self.default_alt_text("description")
    }

    /// `getLocalizedText` with the generic language "x" and the specific language "x-default".
    fn default_alt_text(&self, name: &str) -> Result<Option<&str>, XmpError> {
        let bad_path = |message| XmpError::new(XmpErrorCode::BadXPath, message);
        let Some(array) = self.property(NS_DC, name) else {
            return Ok(None);
        };
        if !array.options().is_array_alt_text() {
            return Err(bad_path("Localized text array is not alt-text"));
        }
        let mut generic = None;
        for item in array.children() {
            if !item.options().is_simple() {
                return Err(bad_path("Alt-text array item is not simple"));
            }
            let language = match item.qualifiers().next() {
                Some(qualifier) if qualifier.is_language() => qualifier.data.value.as_str(),
                _ => return Err(bad_path("Alt-text array item has no language qualifier")),
            };
            if language == X_DEFAULT {
                return Ok(Some(&item.data.value));
            }
            if generic.is_none() && language.starts_with('x') {
                generic = Some(item);
            }
        }
        let item = generic.or_else(|| array.children().next());
        Ok(item.map(|item| item.data.value.as_str()))
    }

    pub fn creator(&self) -> Result<Option<Vec<&str>>, XmpError> {
        let Some(array) = self.property(NS_DC, "creator") else {
            return Ok(None);
        };
        if !array.options().is_array_ordered() {
            return Err(XmpError::new(
                XmpErrorCode::BadValue,
                "Creator property of dublin core schema is not an ordered array",
            ));
        }
        array
            .children()
            .map(|item| {
                if item.options().is_simple() {
                    Ok(item.data.value.as_str())
                } else {
                    Err(XmpError::new(
                        XmpErrorCode::BadValue,
                        "Some entry in creator property of dublin core schema is not simple text",
                    ))
                }
            })
            .collect::<Result<_, _>>()
            .map(Some)
    }

    pub fn keywords(&self) -> Result<Option<&str>, XmpError> {
        self.simple_text_property(NS_PDF, "Keywords")
    }

    pub fn producer(&self) -> Result<Option<&str>, XmpError> {
        self.simple_text_property(NS_PDF, "Producer")
    }

    pub fn creator_tool(&self) -> Result<Option<&str>, XmpError> {
        self.simple_text_property(NS_XMP, "CreatorTool")
    }

    pub fn create_date(&self) -> Result<Option<XmpDateTime>, XmpError> {
        self.simple_text_property(NS_XMP, "CreateDate")?
            .map(XmpDateTime::parse)
            .transpose()
    }

    pub fn modify_date(&self) -> Result<Option<XmpDateTime>, XmpError> {
        self.simple_text_property(NS_XMP, "ModifyDate")?
            .map(XmpDateTime::parse)
            .transpose()
    }
}

fn is_named(data: &XmpNodeData, namespace_uri: &str, name: &str) -> bool {
    data.namespace_uri.as_deref() == Some(namespace_uri) && local_name(data) == name
}

fn local_name(data: &XmpNodeData) -> &str {
    data.name
        .split_once(':')
        .map_or(&*data.name, |(_, local)| local)
}

/// A property, a field, an array item or a qualifier.
#[derive(Clone, Copy, Debug)]
pub struct XmpNode<'a> {
    tree: &'a XmpTree,
    id: XmpNodeId,
    data: &'a XmpNodeData,
}

impl<'a> XmpNode<'a> {
    pub fn id(self) -> XmpNodeId {
        self.id
    }

    /// The prefix in the document. None in a default namespace, and None for a qualifier that
    /// was an attribute.
    pub fn prefix(self) -> Option<&'a str> {
        self.data.original_prefix.as_deref()
    }

    /// None for array items and for qualifiers that were attributes.
    pub fn namespace_uri(self) -> Option<&'a str> {
        self.data.namespace_uri.as_deref()
    }

    /// The local name, "[]" for an array item.
    pub fn name(self) -> &'a str {
        local_name(self.data)
    }

    /// The name with the registered prefix. A qualifier that was an attribute has its name in
    /// the document.
    pub fn qualified_name(self) -> &'a str {
        &self.data.name
    }

    /// Empty for structs and arrays.
    pub fn value(self) -> &'a str {
        &self.data.value
    }

    pub fn options(self) -> PropertyOptions {
        self.data.options
    }

    pub fn children(self) -> impl ExactSizeIterator<Item = XmpNode<'a>> {
        self.nodes(&self.data.children)
    }

    /// xml:lang comes first, then rdf:type.
    pub fn qualifiers(self) -> impl ExactSizeIterator<Item = XmpNode<'a>> {
        self.nodes(&self.data.qualifiers)
    }

    fn nodes(self, ids: &'a [XmpNodeId]) -> impl ExactSizeIterator<Item = XmpNode<'a>> {
        let tree = self.tree;
        ids.iter().map(move |&id| XmpNode {
            tree,
            id,
            data: tree.node(id),
        })
    }

    fn is_language(self) -> bool {
        &*self.data.name == XML_LANG
    }

    /// Whether the node has children and each of them has a language.
    pub fn is_language_alternative(self) -> bool {
        !self.data.children.is_empty()
            && self
                .children()
                .all(|child| child.qualifiers().any(XmpNode::is_language))
    }

    /// The value of the x-default child, else of the first child with a language.
    pub fn language_alternative(self) -> Option<&'a str> {
        let mut first = None;
        for child in self.children() {
            for language in child
                .qualifiers()
                .filter(|qualifier| qualifier.is_language())
            {
                if language.value() == X_DEFAULT {
                    return Some(child.value());
                }
                first = first.or(Some(child.value()));
            }
        }
        first
    }
}

/// `Integer.parseInt`, which accepts a sign and all decimal digits of Unicode.
fn parse_java_int(text: &str) -> Option<i32> {
    let (digits, sign) = match text.strip_prefix('-') {
        Some(digits) => (digits, -1),
        None => (text.strip_prefix('+').unwrap_or(text), 1),
    };
    if digits.is_empty() {
        return None;
    }
    digits.chars().try_fold(0_i32, |value, c| {
        let code = u32::from(c);
        let digit = DIGIT_ZEROS
            .iter()
            .find_map(|zero| code.checked_sub(*zero).filter(|d| *d < 10))?;
        value.checked_mul(10)?.checked_add(sign * digit as i32)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_integers_like_java() {
        let cases = [
            ("1", Some(1)),
            ("+01", Some(1)),
            ("-1", Some(-1)),
            ("\u{661}", Some(1)),
            ("\u{FF12}0", Some(20)),
            ("-2147483648", Some(i32::MIN)),
            ("2147483648", None),
            (" 1", None),
            ("1 ", None),
            ("", None),
            ("+", None),
            ("+-1", None),
            ("\u{1D7CE}", None),
        ];
        for (text, expected) in cases {
            assert_eq!(parse_java_int(text), expected, "{text:?}");
        }
    }
}
