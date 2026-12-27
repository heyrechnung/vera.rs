// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/form/PDAcroForm.java,
// pd/form/PDFormField.java, pd/form/PDSignatureField.java

use std::collections::HashSet;

use vera_parser::cos::{CosObject, CosType, Name};
use vera_parser::{Error, Result};

use super::action::{ActionTrigger, PdAdditionalActions};
use super::document::{array_items, dictionary_based_key, typed_key};
use super::name_tree::AncestorKeys;
use super::signature::PdSignature;

/// Steps from a field to the first `FT`, a loop never finds one.

#[derive(Debug, Clone)]
pub struct PdAcroForm {
    object: CosObject,
}

impl PdAcroForm {
    pub fn new(object: CosObject) -> Self {
        PdAcroForm { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// Empty if the entry is missing.
    pub fn need_appearances(&self) -> CosObject {
        self.object.key("NeedAppearances").unwrap_or_default()
    }

    pub fn fields(&self) -> Result<Vec<PdFormField>> {
        array_items(&self.object, "Fields")
            .into_iter()
            .filter(|item| item.cos_type().is_dictionary_based())
            .map(|item| PdFormField::new(item, &AncestorKeys::default()))
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct PdFormField {
    object: CosObject,
    ancestors: AncestorKeys,
}

impl PdFormField {
    /// `createTypedFormField`
    fn new(object: CosObject, ancestors: &AncestorKeys) -> Result<Self> {
        check_field_type(&object)?;
        let ancestors = ancestors.with(&object, "Loop form field tree")?;
        Ok(PdFormField { object, ancestors })
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// `getFT()`: the first `FT` on the way up, `None` if it is no name.
    pub fn ft(&self) -> Option<Name> {
        let mut visited = HashSet::new();
        let mut current = self.object.clone();
        loop {
            let object = current.direct_base();
            let value = object.key("FT").unwrap_or_default();
            if !value.is_empty() {
                return value.name();
            }
            visited.extend(current.reference_key());
            current = dictionary_based_key(&object, "Parent")?;
            if current
                .reference_key()
                .is_some_and(|key| visited.contains(&key))
            {
                return None;
            }
        }
    }

    /// `getActions()`: also a stream, unlike the other additional actions.
    pub fn actions(&self) -> Option<PdAdditionalActions> {
        dictionary_based_key(&self.object, "AA")
            .map(|object| PdAdditionalActions::new(object, ActionTrigger::FormField))
    }

    /// Kids without `T` are not fields.
    pub fn child_form_fields(&self) -> Result<Vec<PdFormField>> {
        array_items(&self.object, "Kids")
            .into_iter()
            .filter(|item| {
                item.cos_type().is_dictionary_based() && item.known_key("T") == Some(true)
            })
            .map(|item| PdFormField::new(item, &self.ancestors))
            .collect()
    }

    pub fn struct_parent(&self) -> Option<i64> {
        self.object.integer_key("StructParent")
    }

    /// `PDSignatureField.getSignature()`: `V` is not inherited.
    pub fn signature(&self) -> Option<PdSignature> {
        typed_key(&self.object, "V", CosType::Dictionary)
            .map(|value| PdSignature::new(value.direct_base()))
    }

    /// `PDSignatureField.getSignatureReference()`
    pub fn signature_reference(&self) -> CosObject {
        self.object.key("V").unwrap_or_default()
    }
}

/// Java looks up the type once more to pick the class of a field, without a
/// check for loops. The class itself follows from `ft()`.
fn check_field_type(field: &CosObject) -> Result<()> {
    let mut current = field.clone();
    let mut depth = 0;
    loop {
        let object = current.direct_base();
        if object.name_key("FT").is_some() {
            return Ok(());
        }
        match object.key("Parent") {
            Some(parent) => current = parent,
            None => return Ok(()),
        }
        depth += 1;
        if let Some(memory) = current.memory()
            && depth >= memory.budget().limits().max_reference_depth
        {
            return Err(Error::Limit("form field depth"));
        }
    }
}
