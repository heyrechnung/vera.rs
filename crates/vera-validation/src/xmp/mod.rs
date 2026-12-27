// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! XMP schemas: which properties are defined and whether a value has the type of its property.

mod letters;
mod schema_tables;
mod schemas_definition;
mod type_name;
mod validators;
mod xpath;

pub(crate) use schemas_definition::{
    PredefinedSchemas, SchemasDefinition, SchemasDefinitions, extension_schemas_definitions,
};
pub(crate) use validators::{BuiltInTypes, ValidatorsContainer, is_bag};
