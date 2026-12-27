// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDExtGState.java

use std::rc::Rc;

use vera_parser::cos::{CosObject, CosType, Name};

use super::function::function_object;
use super::halftone::halftone_object;
use crate::PdfSpecification;
use crate::model::common::{knows_key, object_id, optional_link, unknown_link, unknown_property};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value, cos};
use crate::pd::ext_g_state::PdExtGState;

const TYPE: &str = "PDExtGState";

struct ExtGState(PdExtGState);

pub(crate) fn ext_g_state_object(state: PdExtGState) -> Object {
    Rc::new(ExtGState(state))
}

/// 2.0 stands for a value of the wrong type, the rules do not allow it.
fn alpha(value: Option<CosObject>) -> ModelResult<Value> {
    Ok(match value {
        Some(value) if !value.is_empty() => {
            let alpha = value.cos_type().is_number().then(|| value.real()).flatten();
            Value::Real(alpha.unwrap_or(2.0))
        }
        _ => Value::Null,
    })
}

impl ExtGState {
    /// Before PDF 2.0 an array names alternatives, the first one counts.
    fn blend_mode(&self, context: &ValidationContext) -> Option<Name> {
        let mode = self.0.cos_bm()?;
        let specification = context.flavour.specification().pdf_specification();
        if mode.cos_type() == CosType::Array && specification != PdfSpecification::Iso32000_2_0 {
            let modes = mode.direct_base();
            return modes.as_array()?.items().iter().find_map(CosObject::name);
        }
        mode.name()
    }
}

impl ModelObject<ValidationContext> for ExtGState {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn id(&self) -> Option<String> {
        object_id(self.0.object(), TYPE)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        let object = self.0.object();
        match name {
            "ca" => alpha(self.0.non_stroking_alpha()),
            "CA" => alpha(self.0.stroking_alpha()),
            "TR2NameValue" => Ok(object.name_key_string_value("TR2").into()),
            "SMaskNameValue" => Ok(object.name_key_string_value("SMask").into()),
            "BMNameValue" => Ok(object.name_key_string_value("BM").into()),
            "containsTR" => Ok(knows_key(object, "TR").into()),
            "containsTR2" => Ok(knows_key(object, "TR2").into()),
            "containsHTP" => Ok(knows_key(object, "HTP").into()),
            "containsHTO" => Ok(knows_key(object, "HTO").into()),
            "containsSMask" => Ok(knows_key(object, "SMask").into()),
            "containsBM" => Ok(knows_key(object, "BM").into()),
            _ => unknown_property(TYPE, name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "HT" => optional_link(self.0.halftone().map(halftone_object)),
            "bm" => optional_link(self.blend_mode(context).map(|mode| cos::blend_mode(&mode))),
            "RI" => {
                let intent = self.0.rendering_intent_name();
                optional_link(intent.map(|intent| cos::rendering_intent(&intent)))
            }
            "customFunctions" => {
                let mut functions = self.0.tr_functions()?;
                functions.extend(self.0.tr2_functions()?);
                Ok(functions
                    .into_iter()
                    .map(|function| Some(function_object(function)))
                    .collect())
            }
            _ => unknown_link(TYPE, name),
        }
    }
}
