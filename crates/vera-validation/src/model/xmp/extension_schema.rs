// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/model/impl/axl/{AXLExtensionSchemasContainer,
// AXLExtensionSchemaObject,AXLExtensionSchemaDefinition,AXLExtensionSchemaProperty,
// AXLExtensionSchemaValueType,AXLExtensionSchemaField}.java

use std::rc::Rc;

use vera_xmp::consts::{NS_PDFA_FIELD, NS_PDFA_PROPERTY, NS_PDFA_SCHEMA, NS_PDFA_TYPE};
use vera_xmp::{XmpMeta, XmpNode, XmpNodeId};

use super::{FlavourContext, string_or_null, unknown_link, unknown_property};
use crate::model::{ModelObject, ModelRef, ModelResult, Value};
use crate::xmp::{BuiltInTypes, SchemasDefinitions, ValidatorsContainer, is_bag};

const CONTAINER_TYPE: &str = "ExtensionSchemasContainer";

/// The property pdfaExtension:schemas.
pub(super) struct ExtensionSchemasContainer {
    metadata: Rc<XmpMeta>,
    node: XmpNodeId,
    schemas: Vec<ExtensionSchemaObject>,
}

impl ExtensionSchemasContainer {
    pub(super) fn new(
        metadata: &Rc<XmpMeta>,
        node: XmpNode<'_>,
        definitions_pdfa_1: &SchemasDefinitions,
        definitions_pdfa_2_3: &SchemasDefinitions,
    ) -> Self {
        let types_without_schema = Rc::new(ValidatorsContainer::new(BuiltInTypes::Basic));
        let find_types = |schema: XmpNode<'_>, definitions: &SchemasDefinitions| {
            schema
                .children()
                .filter(|child| is_named(*child, NS_PDFA_SCHEMA, "namespaceURI"))
                .filter_map(|child| definitions.get(child.value()))
                .last()
                .map_or(&types_without_schema, |definition| definition.validators())
                .clone()
        };
        let schemas = if node.options().is_array() {
            node.children()
                .map(|schema| ExtensionSchemaObject {
                    metadata: Rc::clone(metadata),
                    node: schema.id(),
                    kind: Kind::Definition,
                    types_pdfa_1: find_types(schema, definitions_pdfa_1),
                    types_pdfa_2_3: find_types(schema, definitions_pdfa_2_3),
                })
                .collect()
        } else {
            Vec::new()
        };
        ExtensionSchemasContainer {
            metadata: Rc::clone(metadata),
            node: node.id(),
            schemas,
        }
    }
}

impl<C: FlavourContext> ModelObject<C> for ExtensionSchemasContainer {
    fn object_type(&self) -> &'static str {
        CONTAINER_TYPE
    }

    fn property(&self, name: &str, _: &mut C) -> ModelResult<Value> {
        let node = self.metadata.node(self.node);
        Ok(match name {
            "isValidBag" => Value::Boolean(node.is_some_and(|node| is_bag(node.options()))),
            "prefix" => string_or_null(node.and_then(XmpNode::prefix)),
            _ => return unknown_property(CONTAINER_TYPE, name),
        })
    }

    fn linked_objects(&self, link: &str, _: &mut C) -> ModelResult<Vec<Option<ModelRef<C>>>> {
        match link {
            "ExtensionSchemaDefinitions" => Ok(self
                .schemas
                .iter()
                .map(|schema| Some(Rc::new(schema.clone()) as ModelRef<C>))
                .collect()),
            _ => unknown_link(CONTAINER_TYPE, link),
        }
    }
}

/// The sub types of `ExtensionSchemaObject`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Definition,
    Property,
    ValueType,
    Field,
}

impl Kind {
    fn object_type(self) -> &'static str {
        match self {
            Kind::Definition => "ExtensionSchemaDefinition",
            Kind::Property => "ExtensionSchemaProperty",
            Kind::ValueType => "ExtensionSchemaValueType",
            Kind::Field => "ExtensionSchemaField",
        }
    }

    fn namespace_uri(self) -> &'static str {
        match self {
            Kind::Definition => NS_PDFA_SCHEMA,
            Kind::Property => NS_PDFA_PROPERTY,
            Kind::ValueType => NS_PDFA_TYPE,
            Kind::Field => NS_PDFA_FIELD,
        }
    }

    fn child_names(self) -> &'static [&'static str] {
        match self {
            Kind::Definition => &["namespaceURI", "prefix", "property", "schema", "valueType"],
            Kind::Property => &["category", "description", "name", "valueType"],
            Kind::ValueType => &["description", "field", "namespaceURI", "prefix", "type"],
            Kind::Field => &["description", "name", "valueType"],
        }
    }
}

/// An entry of an extension schema.
#[derive(Clone)]
struct ExtensionSchemaObject {
    metadata: Rc<XmpMeta>,
    node: XmpNodeId,
    kind: Kind,
    types_pdfa_1: Rc<ValidatorsContainer>,
    types_pdfa_2_3: Rc<ValidatorsContainer>,
}

/// What a property says about one child of the entry.
enum Check {
    Prefix,
    Value,
    IsSimple,
    IsOrderedArray,
    IsKnownType,
}

impl ExtensionSchemaObject {
    fn node(&self) -> Option<XmpNode<'_>> {
        self.metadata.node(self.node)
    }

    /// The first child with the name in the namespace of this kind of entry.
    fn child(&self, name: &str) -> Option<XmpNode<'_>> {
        self.node()?
            .children()
            .find(|child| is_named(*child, self.kind.namespace_uri(), name))
    }

    fn undefined_children(&self) -> impl Iterator<Item = XmpNode<'_>> {
        self.node()
            .into_iter()
            .flat_map(XmpNode::children)
            .filter(|child| {
                child.namespace_uri() != Some(self.kind.namespace_uri())
                    || !self.kind.child_names().contains(&child.name())
            })
    }

    fn check(&self, name: &str) -> Option<(&'static str, Check)> {
        let (child, check) = match name {
            "namespaceURIPrefix" => ("namespaceURI", Check::Prefix),
            "isNamespaceURIValidURI" => ("namespaceURI", Check::IsSimple),
            "prefixPrefix" => ("prefix", Check::Prefix),
            "isPrefixValidText" => ("prefix", Check::IsSimple),
            "propertyPrefix" => ("property", Check::Prefix),
            "isPropertyValidSeq" => ("property", Check::IsOrderedArray),
            "schemaPrefix" => ("schema", Check::Prefix),
            "isSchemaValidText" => ("schema", Check::IsSimple),
            "valueTypePrefix" => ("valueType", Check::Prefix),
            "isValueTypeValidSeq" if self.kind == Kind::Definition => {
                ("valueType", Check::IsOrderedArray)
            }
            "isValueTypeValidText" if self.kind != Kind::Definition => {
                ("valueType", Check::IsSimple)
            }
            "isValueTypeDefined" if self.kind != Kind::Definition => {
                ("valueType", Check::IsKnownType)
            }
            "category" => ("category", Check::Value),
            "categoryPrefix" => ("category", Check::Prefix),
            "isCategoryValidText" => ("category", Check::IsSimple),
            "descriptionPrefix" => ("description", Check::Prefix),
            "isDescriptionValidText" => ("description", Check::IsSimple),
            "namePrefix" => ("name", Check::Prefix),
            "isNameValidText" => ("name", Check::IsSimple),
            "fieldPrefix" => ("field", Check::Prefix),
            "isFieldValidSeq" => ("field", Check::IsOrderedArray),
            "typePrefix" => ("type", Check::Prefix),
            "isTypeValidText" => ("type", Check::IsSimple),
            _ => return None,
        };
        self.kind
            .child_names()
            .contains(&child)
            .then_some((child, check))
    }

    /// The items of the first child with the name.
    fn linked<C: FlavourContext>(&self, child: &str, kind: Kind) -> Vec<Option<ModelRef<C>>> {
        self.child(child)
            .filter(|child| child.options().is_array())
            .into_iter()
            .flat_map(XmpNode::children)
            .map(|item| {
                let object = ExtensionSchemaObject {
                    node: item.id(),
                    kind,
                    ..self.clone()
                };
                Some(Rc::new(object) as ModelRef<C>)
            })
            .collect()
    }
}

fn is_named(node: XmpNode<'_>, namespace_uri: &str, name: &str) -> bool {
    node.namespace_uri() == Some(namespace_uri) && node.name() == name
}

impl<C: FlavourContext> ModelObject<C> for ExtensionSchemaObject {
    fn object_type(&self) -> &'static str {
        self.kind.object_type()
    }

    /// A missing child is valid and has no prefix.
    fn property(&self, name: &str, context: &mut C) -> ModelResult<Value> {
        if name == "containsUndefinedFields" {
            return Ok(Value::Boolean(self.undefined_children().next().is_some()));
        }
        if name == "undefinedFields" {
            let fields: Vec<String> = self
                .undefined_children()
                .map(|child| {
                    let namespace_uri = child.namespace_uri().unwrap_or("null");
                    format!("{}({namespace_uri})", child.name())
                })
                .collect();
            return Ok(Value::String(fields.join(",").into()));
        }
        let Some((child_name, check)) = self.check(name) else {
            return unknown_property(self.kind.object_type(), name);
        };
        let child = self.child(child_name);
        let all =
            |is_valid: &dyn Fn(XmpNode<'_>) -> bool| Value::Boolean(child.is_none_or(is_valid));
        Ok(match check {
            Check::Prefix => string_or_null(child.and_then(XmpNode::prefix)),
            Check::Value => string_or_null(child.map(XmpNode::value)),
            Check::IsSimple => all(&|child| child.options().is_simple()),
            Check::IsOrderedArray => all(&|child| child.options().is_array_ordered()),
            Check::IsKnownType => {
                let types = if context.flavour().part() == 1 {
                    &self.types_pdfa_1
                } else {
                    &self.types_pdfa_2_3
                };
                all(&|child| types.is_known_type(child.value()))
            }
        })
    }

    fn linked_objects(&self, link: &str, _: &mut C) -> ModelResult<Vec<Option<ModelRef<C>>>> {
        Ok(match (self.kind, link) {
            (Kind::Definition, "ExtensionSchemaProperties") => {
                self.linked("property", Kind::Property)
            }
            (Kind::Definition, "ExtensionSchemaValueTypes") => {
                self.linked("valueType", Kind::ValueType)
            }
            (Kind::ValueType, "ExtensionSchemaFields") => self.linked("field", Kind::Field),
            _ => return unknown_link(self.kind.object_type(), link),
        })
    }
}
