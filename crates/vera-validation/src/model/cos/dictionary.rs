// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/cos/GFCosDict.java

use std::rc::Rc;

use vera_parser::cos::{CosObject, Name};

use super::super::common::{all_links, key_names, optional_link, unknown_link, unknown_property};
use super::super::metadata::metadata_object;
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use super::{from_value, name};
use crate::pd::metadata::PdMetadata;

/// `object` is a dictionary itself, no reference to one.
pub(crate) fn dictionary(object: &CosObject) -> Object {
    Rc::new(CosDict(object.clone()))
}

struct CosDict(CosObject);

impl ModelObject<ValidationContext> for CosDict {
    fn object_type(&self) -> &'static str {
        "CosDict"
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        dictionary_property("CosDict", &self.0, name)
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        dictionary_links("CosDict", &self.0, name)
    }
}

pub(super) fn dictionary_property(
    object_type: &str,
    object: &CosObject,
    name: &str,
) -> ModelResult<Value> {
    match name {
        "size" => Ok(object.size().map(|size| size as i64).into()),
        "keysString" => Ok(key_names(object).into()),
        _ => unknown_property(object_type, name),
    }
}

pub(super) fn dictionary_links(object_type: &str, object: &CosObject, link: &str) -> Links {
    let dictionary = object.as_dictionary();
    match link {
        "keys" => all_links(dictionary.into_iter().flat_map(|d| d.key_set()).map(name)),
        "values" => dictionary
            .into_iter()
            .flat_map(|dictionary| dictionary.values())
            .map(from_value)
            .collect(),
        "metadata" => {
            let is_catalog = object.name_key("Type") == Some(Name::from("Catalog"));
            let metadata = object
                .key("Metadata")
                .filter(|metadata| !is_catalog && PdMetadata::is_metadata_object(metadata));
            optional_link(metadata.map(|object| metadata_object(PdMetadata::new(object), false)))
        }
        _ => unknown_link(object_type, link),
    }
}
