// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/cos/GFCosFileSpecification.java

use std::rc::Rc;

use vera_parser::cos::{CosDictionary, CosObject};

use super::super::common::{all_links, knows_key};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use super::dictionary::{dictionary_links, dictionary_property};
use super::embedded_file::embedded_file;

const FILE_SPECIFICATION: &str = "CosFileSpecification";

/// `object` is a dictionary or a stream itself, no reference to one.
pub(super) fn file_specification(object: &CosObject) -> Object {
    Rc::new(CosFileSpecification(object.clone()))
}

struct CosFileSpecification(CosObject);

impl CosFileSpecification {
    fn embedded_files(&self) -> Links {
        let files = self.0.key("EF").unwrap_or_default().direct_base();
        let streams = files
            .as_dictionary()
            .map(CosDictionary::embedded_file_streams);
        all_links(streams.into_iter().flatten().map(embedded_file))
    }
}

impl ModelObject<ValidationContext> for CosFileSpecification {
    fn object_type(&self) -> &'static str {
        FILE_SPECIFICATION
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "F" | "UF" => Ok(self.0.string_key(name).into()),
            "AFRelationship" => Ok(self.0.name_key_string_value(name).into()),
            "containsEF" => Ok(knows_key(&self.0, "EF").into()),
            "isAssociatedFile" => Ok(context
                .associated_files
                .contains(self.0.object_key())
                .into()),
            _ => dictionary_property(FILE_SPECIFICATION, &self.0, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "EF" => self.embedded_files(),
            _ => dictionary_links(FILE_SPECIFICATION, &self.0, name),
        }
    }
}
