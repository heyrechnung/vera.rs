// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model FunctionFactory.java,
// GFPDFunction.java, GFPDType0Function.java, GFPDType2Function.java,
// GFPDType3Function.java, GFPDType4Function.java

use std::rc::Rc;

use crate::model::common::{object_id, unknown_link, unknown_property};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value, cos};
use crate::pd::function::{PdFunction, PdFunctionKind};

struct Function(PdFunction);

pub(super) fn function_object(function: PdFunction) -> Object {
    Rc::new(Function(function))
}

impl ModelObject<ValidationContext> for Function {
    fn object_type(&self) -> &'static str {
        match self.0.kind() {
            PdFunctionKind::Unknown => "PDFunction",
            PdFunctionKind::Type0 => "PDType0Function",
            PdFunctionKind::Type2 => "PDType2Function",
            PdFunctionKind::Type3 { .. } => "PDType3Function",
            PdFunctionKind::Type4 => "PDType4Function",
        }
    }

    fn id(&self) -> Option<String> {
        object_id(self.0.object(), self.object_type())
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "FunctionType" => Ok(self.0.object().integer_key("FunctionType").into()),
            _ => unknown_property(self.object_type(), name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match (name, self.0.kind()) {
            ("Functions", PdFunctionKind::Type3 { functions }) => Ok(functions
                .iter()
                .map(|function| Some(function_object(function.clone())))
                .collect()),
            ("operators", PdFunctionKind::Type4) => {
                let operators = self.0.operators()?;
                operators.iter().map(cos::from_value).collect()
            }
            _ => unknown_link(self.object_type(), name),
        }
    }
}
