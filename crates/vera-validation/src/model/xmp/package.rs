// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/model/impl/axl/{AXLXMPPackage,
// AXLMainXMPPackage}.java

use std::cell::OnceCell;
use std::rc::Rc;

use vera_xmp::consts::NS_PDFA_ID;
use vera_xmp::{XmpMeta, XmpNode};

use super::extension_schema::ExtensionSchemasContainer;
use super::pdfa_identification::PdfaIdentification;
use super::property::{PropertyDefinitions, XmpProperty};
use super::{FlavourContext, string_or_null, unknown_link, unknown_property};
use crate::model::{ModelObject, ModelRef, ModelResult, Value};
use crate::xmp::{PredefinedSchemas, SchemasDefinitions, extension_schemas_definitions};

/// `MainXMPPackage` for the metadata of the catalog, `XMPPackage` for all other metadata.
pub struct XmpPackage {
    metadata: Option<Rc<XmpMeta>>,
    is_main: bool,
    is_serialization_valid: bool,
    main_definitions: SchemasDefinitions,
    current_pdfa_1: OnceCell<SchemasDefinitions>,
    current_pdfa_2_3: OnceCell<SchemasDefinitions>,
}

impl XmpPackage {
    /// The metadata of the catalog. If it cannot be read, `metadata` is None and
    /// `is_serialization_valid` is false.
    pub fn main(metadata: Option<Rc<XmpMeta>>, is_serialization_valid: bool) -> Self {
        XmpPackage {
            metadata,
            is_main: true,
            is_serialization_valid,
            main_definitions: SchemasDefinitions::new(),
            current_pdfa_1: OnceCell::new(),
            current_pdfa_2_3: OnceCell::new(),
        }
    }

    /// Any other metadata. The extension schemas of `main_metadata` apply to it, too.
    pub fn other(
        metadata: Option<Rc<XmpMeta>>,
        is_serialization_valid: bool,
        main_metadata: Option<&XmpMeta>,
    ) -> Self {
        XmpPackage {
            is_main: false,
            main_definitions: read_definitions(
                main_metadata,
                PredefinedSchemas::Xmp2005,
                &SchemasDefinitions::new(),
            ),
            ..XmpPackage::main(metadata, is_serialization_valid)
        }
    }

    fn current_pdfa_1(&self) -> &SchemasDefinitions {
        self.current_pdfa_1.get_or_init(|| {
            read_definitions(
                self.metadata.as_deref(),
                PredefinedSchemas::Xmp2004,
                &SchemasDefinitions::new(),
            )
        })
    }

    fn current_pdfa_2_3(&self) -> &SchemasDefinitions {
        self.current_pdfa_2_3.get_or_init(|| {
            read_definitions(
                self.metadata.as_deref(),
                PredefinedSchemas::Xmp2005,
                &self.main_definitions,
            )
        })
    }

    fn contains_pdfa_identification(&self) -> bool {
        self.metadata
            .as_ref()
            .is_some_and(|metadata| metadata.contains_properties_from_namespace(NS_PDFA_ID))
    }

    fn header_attribute(&self, name: &str) -> Option<&str> {
        find_quoted_attribute(self.metadata.as_ref()?.packet_header()?, name)
    }

    fn property_definitions(&self, node: XmpNode<'_>) -> PropertyDefinitions {
        let find = |definitions: &SchemasDefinitions| {
            definitions.get(node.namespace_uri()?).map(Rc::clone)
        };
        PropertyDefinitions {
            is_main_package: self.is_main,
            main: find(&self.main_definitions),
            current_pdfa_1: find(self.current_pdfa_1()),
            current_pdfa_2_3: find(self.current_pdfa_2_3()),
        }
    }
}

fn read_definitions(
    metadata: Option<&XmpMeta>,
    predefined: PredefinedSchemas,
    main_definitions: &SchemasDefinitions,
) -> SchemasDefinitions {
    match metadata.and_then(XmpMeta::extension_schemas_node) {
        Some(schemas) => extension_schemas_definitions(schemas, predefined, main_definitions),
        None => SchemasDefinitions::new(),
    }
}

/// The first `name = "value"` anywhere in the text, also inside of other attributes.
fn find_quoted_attribute<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let last_quotes = [('\'', text.rfind('\'')), ('"', text.rfind('"'))];
    text.match_indices(name).find_map(|(index, _)| {
        let value = skip_white_space(text.get(index + name.len()..)?).strip_prefix('=')?;
        let quoted = skip_white_space(value);
        let quote = quoted.chars().next()?;
        let start = text.len() - quoted.len() + 1;
        let (_, last) = last_quotes.iter().find(|(c, _)| *c == quote)?;
        if last.is_none_or(|last| last < start) {
            return None;
        }
        text.get(start..)?.split(quote).next()
    })
}

/// `\s*` of a Java regular expression
fn skip_white_space(text: &str) -> &str {
    text.trim_start_matches([' ', '\t', '\n', '\u{b}', '\u{c}', '\r'])
}

impl<C: FlavourContext + 'static> ModelObject<C> for XmpPackage {
    fn object_type(&self) -> &'static str {
        if self.is_main {
            "MainXMPPackage"
        } else {
            "XMPPackage"
        }
    }

    fn property(&self, name: &str, _: &mut C) -> ModelResult<Value> {
        let metadata = self.metadata.as_deref();
        Ok(match name {
            "isSerializationValid" => Value::Boolean(self.is_serialization_valid),
            "actualEncoding" => string_or_null(metadata.and_then(XmpMeta::actual_encoding)),
            "bytes" => string_or_null(self.header_attribute("bytes")),
            "encoding" => string_or_null(self.header_attribute("encoding")),
            "containsPDFAIdentification" if self.is_main => {
                Value::Boolean(self.contains_pdfa_identification())
            }
            _ => return unknown_property(ModelObject::<C>::object_type(self), name),
        })
    }

    fn linked_objects(&self, link: &str, _: &mut C) -> ModelResult<Vec<Option<ModelRef<C>>>> {
        let Some(metadata) = &self.metadata else {
            return Ok(Vec::new());
        };
        Ok(match link {
            "Properties" => metadata
                .properties()
                .map(|node| {
                    let definitions = self.property_definitions(node);
                    let property = XmpProperty::new(metadata, node, definitions);
                    Some(Rc::new(property) as ModelRef<C>)
                })
                .collect(),
            "ExtensionSchemasContainers" => metadata
                .extension_schemas_node()
                .map(|node| {
                    let container = ExtensionSchemasContainer::new(
                        metadata,
                        node,
                        self.current_pdfa_1(),
                        self.current_pdfa_2_3(),
                    );
                    Some(Rc::new(container) as ModelRef<C>)
                })
                .into_iter()
                .collect(),
            "PDFAIdentification" if self.is_main => self
                .contains_pdfa_identification()
                .then(|| Some(Rc::new(PdfaIdentification::new(Rc::clone(metadata))) as ModelRef<C>))
                .into_iter()
                .collect(),
            // No PDF/A rule applies to it.
            "PDFUAIdentification" if self.is_main => Vec::new(),
            _ => return unknown_link(ModelObject::<C>::object_type(self), link),
        })
    }
}
