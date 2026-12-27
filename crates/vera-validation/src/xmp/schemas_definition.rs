// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/model/tools/xmp/{SchemasDefinition,
// PredefinedSchemasDefinition,SchemasDefinitionCreator}.java

use std::collections::HashMap;
use std::rc::Rc;

use vera_xmp::XmpNode;
use vera_xmp::consts::{NS_PDFA_PROPERTY, NS_PDFA_SCHEMA};

use super::schema_tables::{COMMON_SCHEMAS, PDFA_1_SCHEMAS, PDFA_2_3_SCHEMAS, Schema};
use super::validators::{BuiltInTypes, ValidatorsContainer, last_child_value};
use crate::model::ModelResult;

/// Definitions from extension schemas by namespace.
pub(crate) type SchemasDefinitions = HashMap<String, Rc<SchemasDefinition>>;

/// The properties and types of one extension schema.
#[derive(Debug)]
pub(crate) struct SchemasDefinition {
    property_types: HashMap<String, String>,
    validators: Rc<ValidatorsContainer>,
}

impl SchemasDefinition {
    pub(crate) fn validators(&self) -> &Rc<ValidatorsContainer> {
        &self.validators
    }

    pub(crate) fn property_type(&self, name: &str) -> Option<&str> {
        self.property_types.get(name).map(String::as_str)
    }

    /// The first definition of a property wins. One with an unknown type does not count.
    fn register_property(&mut self, name: &str, value_type: &str) {
        if self.validators.is_known_type(value_type) && !self.property_types.contains_key(name) {
            self.property_types
                .insert(name.to_owned(), value_type.to_owned());
        }
    }
}

/// The schemas that XMP itself defines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PredefinedSchemas {
    /// XMP 2004 for PDF/A-1
    Xmp2004,
    /// XMP 2005 for the other parts
    Xmp2005,
}

impl PredefinedSchemas {
    pub(crate) fn property_type(self, node: XmpNode<'_>) -> Option<&'static str> {
        let namespace_uri = node.namespace_uri()?;
        COMMON_SCHEMAS
            .iter()
            .chain(self.additional_schemas())
            .filter(|schema| schema.namespace_uri == namespace_uri)
            .flat_map(|schema| schema.properties)
            .find_map(|&(name, value_type)| (name == node.name()).then_some(value_type))
    }

    pub(crate) fn validate(self, node: XmpNode<'_>, value_type: &str) -> ModelResult<bool> {
        ValidatorsContainer::new(self.built_in_types()).validate(node, value_type)
    }

    fn additional_schemas(self) -> &'static [Schema] {
        match self {
            PredefinedSchemas::Xmp2004 => PDFA_1_SCHEMAS,
            PredefinedSchemas::Xmp2005 => PDFA_2_3_SCHEMAS,
        }
    }

    fn built_in_types(self) -> BuiltInTypes {
        match self {
            PredefinedSchemas::Xmp2004 => BuiltInTypes::Pdfa1,
            PredefinedSchemas::Xmp2005 => BuiltInTypes::Pdfa2And3,
        }
    }
}

/// Reads the property pdfaExtension:schemas. A schema whose namespace also occurs in
/// `main_definitions` knows the types from there.
pub(crate) fn extension_schemas_definitions(
    schemas: XmpNode<'_>,
    predefined: PredefinedSchemas,
    main_definitions: &SchemasDefinitions,
) -> SchemasDefinitions {
    let mut definitions = SchemasDefinitions::new();
    if !schemas.options().is_array() {
        return definitions;
    }
    for schema in schemas.children() {
        let last_array = |name: &str| {
            schema
                .children()
                .filter(|child| {
                    child.namespace_uri() == Some(NS_PDFA_SCHEMA)
                        && child.name() == name
                        && child.options().is_array()
                })
                .last()
        };
        let namespace_uri = last_child_value(schema, NS_PDFA_SCHEMA, "namespaceURI");
        let (Some(namespace_uri), Some(properties)) = (namespace_uri, last_array("property"))
        else {
            continue;
        };
        let mut validators = match main_definitions.get(namespace_uri) {
            Some(main) => ValidatorsContainer::copy_of(Rc::clone(&main.validators)),
            None => ValidatorsContainer::new(predefined.built_in_types()),
        };
        if let Some(value_types) = last_array("valueType") {
            validators.register_types(value_types);
        }
        let mut definition = SchemasDefinition {
            property_types: HashMap::new(),
            validators: Rc::new(validators),
        };
        for property in properties.children() {
            let name = last_child_value(property, NS_PDFA_PROPERTY, "name");
            let value_type = last_child_value(property, NS_PDFA_PROPERTY, "valueType");
            if let (Some(name), Some(value_type)) = (name, value_type) {
                definition.register_property(name, value_type);
            }
        }
        definitions.insert(namespace_uri.to_owned(), Rc::new(definition));
    }
    definitions
}
