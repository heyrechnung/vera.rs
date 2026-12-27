// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/pd/{GFPDAcroForm, GFPDFormField, GFPDTextField}.java,
// impl/pd/signature/GFPDSignatureField.java

use std::rc::Rc;

use vera_parser::cos::{CosType, Name};

use super::super::common::{knows_key, object_id, optional_link, unknown_link};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use super::action::additional_actions_link;
use super::signature::signature_object;
use super::{object_property, structure_parent_lang};
use crate::pd::form::{PdAcroForm, PdFormField};

const ACRO_FORM: &str = "PDAcroForm";

pub(super) fn form_object(form: PdAcroForm) -> Object {
    Rc::new(AcroForm(form))
}

struct AcroForm(PdAcroForm);

impl AcroForm {
    /// True for a value that is no boolean, which fails the check.
    fn need_appearances(&self) -> Option<bool> {
        let value = self.0.need_appearances();
        match value.cos_type() {
            CosType::Boolean => value.boolean(),
            _ if value.is_empty() => None,
            _ => Some(true),
        }
    }
}

impl ModelObject<ValidationContext> for AcroForm {
    fn object_type(&self) -> &'static str {
        ACRO_FORM
    }

    fn id(&self) -> Option<String> {
        object_id(self.0.object(), ACRO_FORM)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "NeedAppearances" => Ok(self.need_appearances().into()),
            "containsXFA" => Ok(knows_key(self.0.object(), "XFA").into()),
            _ => object_property(ACRO_FORM, self.0.object(), name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "formFields" => fields_link(self.0.fields()?),
            _ => unknown_link(ACRO_FORM, name),
        }
    }
}

fn fields_link(fields: Vec<PdFormField>) -> Links {
    Ok(fields
        .into_iter()
        .map(|field| {
            let object_type = match field.ft().as_ref().map(Name::as_bytes) {
                Some(b"Sig") => "PDSignatureField",
                Some(b"Tx") => "PDTextField",
                _ => "PDFormField",
            };
            Some(Rc::new(FormField { field, object_type }) as Object)
        })
        .collect())
}

struct FormField {
    field: PdFormField,
    object_type: &'static str,
}

impl ModelObject<ValidationContext> for FormField {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn id(&self) -> Option<String> {
        object_id(self.field.object(), self.object_type)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "FT" => Ok(self.field.ft().map(|name| name.value()).into()),
            "containsAA" => Ok(knows_key(self.field.object(), "AA").into()),
            _ => object_property(self.object_type, self.field.object(), name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "V" => {
                let signature = self.field.signature();
                let reference = self.field.signature_reference().reference_key();
                optional_link(
                    signature.map(|signature| signature_object(signature, reference, context)),
                )
            }
            "AA" => additional_actions_link(self.field.actions()),
            "Lang" => structure_parent_lang(self.field.struct_parent(), context),
            "Kids" => fields_link(self.field.child_form_fields()?),
            _ => unknown_link(self.object_type, name),
        }
    }
}
