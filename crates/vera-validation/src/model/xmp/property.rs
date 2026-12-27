// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/model/impl/axl/{AXLXMPProperty,AXLXMPLangAlt,
// AXLXMPMMHistoryProperty}.java

use std::rc::Rc;

use vera_xmp::consts::NS_XMP_MM;
use vera_xmp::{XmpMeta, XmpNode, XmpNodeId};

use super::{FlavourContext, unknown_link, unknown_property};
use crate::model::{ModelObject, ModelRef, ModelResult, Value};
use crate::xmp::{PredefinedSchemas, SchemasDefinition};

const HISTORY_TYPE: &str = "XMPMMHistoryProperty";

/// `XMPProperty` and its sub types `XMPLangAlt` and `XMPMMHistoryProperty`.
pub(super) struct XmpProperty {
    metadata: Rc<XmpMeta>,
    node: XmpNodeId,
    object_type: &'static str,
    definitions: PropertyDefinitions,
}

/// The extension schemas for the namespace of a property.
pub(super) struct PropertyDefinitions {
    pub is_main_package: bool,
    /// From the main package, if the property is in another one.
    pub main: Option<Rc<SchemasDefinition>>,
    pub current_pdfa_1: Option<Rc<SchemasDefinition>>,
    pub current_pdfa_2_3: Option<Rc<SchemasDefinition>>,
}

impl XmpProperty {
    pub(super) fn new(
        metadata: &Rc<XmpMeta>,
        node: XmpNode<'_>,
        definitions: PropertyDefinitions,
    ) -> Self {
        let object_type = if node.namespace_uri() == Some(NS_XMP_MM) && node.name() == "History" {
            HISTORY_TYPE
        } else if node.is_language_alternative() {
            "XMPLangAlt"
        } else {
            "XMPProperty"
        };
        XmpProperty {
            metadata: Rc::clone(metadata),
            node: node.id(),
            object_type,
            definitions,
        }
    }

    /// Calls `read` with the definition that applies to the property. None if nothing defines it.
    fn with_definition<T>(
        &self,
        node: XmpNode<'_>,
        is_pdfa_1: bool,
        read: impl Fn(Definition<'_>) -> T,
    ) -> Option<T> {
        let definitions = &self.definitions;
        let (current, main, predefined) = if is_pdfa_1 {
            (
                &definitions.current_pdfa_1,
                &None,
                PredefinedSchemas::Xmp2004,
            )
        } else {
            (
                &definitions.current_pdfa_2_3,
                &definitions.main,
                PredefinedSchemas::Xmp2005,
            )
        };
        for schemas in [current, main].into_iter().flatten() {
            if let Some(value_type) = schemas.property_type(node.name()) {
                return Some(read(Definition::Extension(schemas, value_type)));
            }
        }
        let value_type = predefined.property_type(node)?;
        Some(read(Definition::Predefined(predefined, value_type)))
    }
}

/// Where a property is defined, and its type.
enum Definition<'a> {
    Extension(&'a SchemasDefinition, &'a str),
    Predefined(PredefinedSchemas, &'static str),
}

fn is_defined(definition: &Option<Rc<SchemasDefinition>>, node: XmpNode<'_>) -> bool {
    definition
        .as_ref()
        .is_some_and(|schemas| schemas.property_type(node.name()).is_some())
}

impl<C: FlavourContext> ModelObject<C> for XmpProperty {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn id(&self) -> Option<String> {
        let node = self.metadata.node(self.node)?;
        Some(format!(
            "{} - {}:{}",
            node.namespace_uri().unwrap_or("null"),
            node.prefix().unwrap_or("null"),
            node.name()
        ))
    }

    fn property(&self, name: &str, context: &mut C) -> ModelResult<Value> {
        let Some(node) = self.metadata.node(self.node) else {
            return Ok(Value::Null);
        };
        let is_pdfa_1 = context.flavour().part() == 1;
        let definitions = &self.definitions;
        Ok(match name {
            "isPredefinedInXMP2004" => {
                Value::Boolean(PredefinedSchemas::Xmp2004.property_type(node).is_some())
            }
            "isPredefinedInXMP2005" => {
                Value::Boolean(PredefinedSchemas::Xmp2005.property_type(node).is_some())
            }
            "isDefinedInCurrentPackage" => Value::Boolean(is_defined(
                if is_pdfa_1 {
                    &definitions.current_pdfa_1
                } else {
                    &definitions.current_pdfa_2_3
                },
                node,
            )),
            // The main package uses the definitions for PDF/A-2 and later here, even in PDF/A-1.
            "isDefinedInMainPackage" => Value::Boolean(is_defined(
                if definitions.is_main_package {
                    &definitions.current_pdfa_2_3
                } else {
                    &definitions.main
                },
                node,
            )),
            "isValueTypeCorrect" => self
                .with_definition(node, is_pdfa_1, |definition| match definition {
                    Definition::Extension(schemas, value_type) => {
                        schemas.validators().validate(node, value_type)
                    }
                    Definition::Predefined(schemas, value_type) => {
                        schemas.validate(node, value_type)
                    }
                })
                .transpose()?
                .map_or(Value::Null, Value::Boolean),
            "predefinedType" => self
                .with_definition(node, is_pdfa_1, |definition| match definition {
                    Definition::Extension(_, value_type) => Value::String(value_type.into()),
                    Definition::Predefined(_, value_type) => Value::String(value_type.into()),
                })
                .unwrap_or(Value::Null),
            _ => return unknown_property(self.object_type, name),
        })
    }

    fn linked_objects(&self, link: &str, _: &mut C) -> ModelResult<Vec<Option<ModelRef<C>>>> {
        match link {
            // No rule applies to the events.
            "ResourceEvents" if self.object_type == HISTORY_TYPE => Ok(Vec::new()),
            _ => unknown_link(self.object_type, link),
        }
    }
}
