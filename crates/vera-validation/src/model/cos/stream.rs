// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/cos/{GFCosStream, GFCosFilter}.java

use std::rc::Rc;

use vera_parser::Error;
use vera_parser::cos::{CosDictionary, CosObject, CosType, Name};

use super::super::common::{printed, unknown_link, unknown_property};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use super::dictionary::{dictionary_links, dictionary_property};

/// `object` is a stream itself, no reference to one. Fails like the
/// constructor of the original.
pub(crate) fn stream(object: &CosObject) -> ModelResult<Object> {
    Ok(Rc::new(CosStreamObject {
        file_filter: file_filter(&object.key("FFilter").unwrap_or_default())?,
        object: object.clone(),
    }))
}

struct CosStreamObject {
    object: CosObject,
    file_filter: Option<String>,
}

impl CosStreamObject {
    fn entry(&self, key: &str) -> CosObject {
        self.object.key(key).unwrap_or_default()
    }

    fn length(&self) -> Option<i64> {
        let length = self.entry("Length");
        length.cos_type().is_number().then(|| length.integer())?
    }

    fn filters(&self) -> Links {
        let Some(stream) = self.object.as_stream() else {
            return Ok(Vec::new());
        };
        let filters = stream.filters();
        let mut params = self.entry("DecodeParms");
        let mut objects = Vec::new();
        if let [filter] = filters.names() {
            if let Some(array) = params.as_array() {
                params = array.at(0);
            }
            objects.push(Some(filter_object(filter.as_ref(), &params)?));
            return Ok(objects);
        }
        for (index, filter) in filters.names().iter().enumerate() {
            if !params.is_empty() {
                if params.cos_type() != CosType::Array || params.size() <= Some(index) {
                    continue;
                }
                // the item replaces the array for all filters that follow
                params = params.at(index).unwrap_or_default();
            }
            objects.push(Some(filter_object(filter.as_ref(), &params)?));
        }
        Ok(objects)
    }
}

fn file_filter(filter: &CosObject) -> ModelResult<Option<String>> {
    match filter.cos_type() {
        CosType::Name => return Ok(filter.string()),
        CosType::Array => {}
        _ => return Ok(None),
    }
    let Some(filters) = filter.as_array() else {
        return Err(Error::runtime("FFilter refers to an array").into());
    };
    let names: Vec<String> = filters
        .items()
        .iter()
        .filter_map(CosObject::name)
        .map(|name| name.to_string())
        .collect();
    if names.is_empty() {
        return Err(Error::runtime("FFilter is an array without names").into());
    }
    Ok(Some(names.join(" ")))
}

impl ModelObject<ValidationContext> for CosStreamObject {
    fn object_type(&self) -> &'static str {
        "CosStream"
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "Length" => Ok(self.length().into()),
            "realLength" => Ok(self.object.real_stream_size().into()),
            "F" | "FDecodeParms" => printed(&self.entry(name)),
            "FFilter" => Ok(self.file_filter.clone().into()),
            "streamKeywordCRLFCompliant" => {
                Ok(self.object.is_stream_keyword_crlf_compliant().into())
            }
            "endstreamKeywordEOLCompliant" => {
                Ok(self.object.is_endstream_keyword_eol_compliant().into())
            }
            _ => dictionary_property("CosStream", &self.object, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "filters" => self.filters(),
            _ => dictionary_links("CosStream", &self.object, name),
        }
    }
}

/// A reference to parameters counts as no parameters.
fn filter_object(filter: Option<&Name>, params: &CosObject) -> ModelResult<Object> {
    let filter = filter.ok_or_else(|| Error::runtime("Filter of a stream is no name"))?;
    let params = params.as_dictionary();
    let decode_params = if *filter == "Crypt" {
        params.map_or(Some("Identity".to_owned()), |params: &CosDictionary| {
            params.name_key_string_value("Name")
        })
    } else if params.is_some() {
        Some("Custom".to_owned())
    } else {
        Some("Default".to_owned())
    };
    Ok(Rc::new(CosFilter {
        name: filter.clone(),
        decode_params,
    }))
}

struct CosFilter {
    name: Name,
    decode_params: Option<String>,
}

impl ModelObject<ValidationContext> for CosFilter {
    fn object_type(&self) -> &'static str {
        "CosFilter"
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "internalRepresentation" => Ok(self.name.value().into()),
            "decodeParms" => Ok(self.decode_params.clone().into()),
            _ => unknown_property("CosFilter", name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link("CosFilter", name)
    }
}
