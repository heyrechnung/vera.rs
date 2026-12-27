// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDHalftone.java

use std::rc::Rc;

use vera_parser::cos::{CosType, Name};

use super::function::function_object;
use crate::model::common::{object_id, optional_link, unknown_link, unknown_property};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use crate::pd::halftone::PdHalftone;

const TYPE: &str = "PDHalftone";

struct Halftone {
    halftone: PdHalftone,
    /// The key in the halftone of type 5 it belongs to.
    colorant_name: Option<Name>,
}

pub(super) fn halftone_object(halftone: PdHalftone) -> Object {
    Rc::new(Halftone {
        halftone,
        colorant_name: None,
    })
}

impl Halftone {
    fn is_default(&self) -> bool {
        let name = self.halftone.object().name();
        name.is_some_and(|name| name == "Default")
    }

    fn halftone_type(&self) -> Option<i64> {
        if self.is_default() {
            return Some(1);
        }
        self.halftone.halftone_type()
    }
}

impl ModelObject<ValidationContext> for Halftone {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn id(&self) -> Option<String> {
        object_id(self.halftone.object(), TYPE)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "HalftoneType" => Ok(self.halftone_type().into()),
            "HalftoneName" if self.is_default() => Ok(Value::Null),
            "HalftoneName" => Ok(self.halftone.halftone_name().into()),
            "colorantName" => Ok(self.colorant_name.as_ref().map(Name::value).into()),
            "TransferFunction" => {
                let function = self.halftone.object().key("TransferFunction");
                let function = function.unwrap_or_default();
                match function.cos_type() {
                    _ if function.is_empty() => Ok(Value::Null),
                    CosType::Null => Ok(Value::Null),
                    CosType::Name => Ok(function.name().map(|name| name.value()).into()),
                    _ => Ok(function.to_java_string()?.into()),
                }
            }
            _ => unknown_property(TYPE, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "halftones" => {
                if self.halftone_type() != Some(5) {
                    return Ok(Vec::new());
                }
                let object = self.halftone.object();
                let halftones = object.key_set().unwrap_or_default().into_iter();
                Ok(halftones
                    .filter_map(|key| {
                        let value = object.key(&key)?;
                        value.cos_type().is_dictionary_based().then(|| {
                            Some(Rc::new(Halftone {
                                halftone: PdHalftone::new(value),
                                colorant_name: Some(key),
                            }) as Object)
                        })
                    })
                    .collect())
            }
            "customFunction" => optional_link(
                self.halftone
                    .custom_transfer_function()?
                    .map(function_object),
            ),
            _ => unknown_link(TYPE, name),
        }
    }
}
