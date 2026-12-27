// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model
// GFOpMarkedContent.java, MarkedContentHelper.java

use std::rc::Rc;

use vera_parser::cos::{CosObject, CosType};
use vera_parser::{Error, Result};

use crate::model::{ModelResult, ValidationContext};
use crate::pd::structure::StructureElementAccessObject;

/// What text inside of `BMC` or `BDC` has to know about it and the sequences
/// around it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct MarkedContent {
    /// 0 without a property dictionary.
    pub id: u64,
    /// The property dictionary is an operand, not an entry of the resources.
    pub is_local: bool,
    /// `getInheritedMCID()`
    pub mcid: Option<i64>,
    actual_text: ActualText,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActualText {
    Missing,
    Present,
    /// Given as a reference, which fails when it is read.
    Reference,
}

impl MarkedContent {
    pub fn new(
        properties: Option<&CosObject>,
        id: u64,
        is_local: bool,
        parent: Option<&MarkedContent>,
    ) -> MarkedContent {
        let find = |name, cos_type| {
            properties.and_then(|properties| attribute(properties, name, cos_type))
        };
        let mcid = find("MCID", CosType::Integer).and_then(|mcid| mcid.integer());
        let actual_text = match find("ActualText", CosType::String) {
            Some(text) if text.is_indirect() => ActualText::Reference,
            Some(_) => ActualText::Present,
            None => parent.map_or(ActualText::Missing, |parent| parent.actual_text),
        };
        MarkedContent {
            id,
            is_local,
            mcid: mcid.or(parent.and_then(|parent| parent.mcid)),
            actual_text,
        }
    }
}

/// `getAttribute`
pub(super) fn attribute(
    properties: &CosObject,
    name: &str,
    cos_type: CosType,
) -> Option<CosObject> {
    properties
        .key(name)
        .filter(|value| value.cos_type() == cos_type)
}

/// `getStringAttribute`: Java casts the value without following a reference.
pub(super) fn string_attribute(properties: &CosObject, name: &str) -> Result<Option<CosObject>> {
    match attribute(properties, name, CosType::String) {
        Some(text) if text.is_indirect() => Err(reference_error()),
        text => Ok(text),
    }
}

fn reference_error() -> Error {
    Error::runtime("ClassCastException: string of a property dictionary is a reference")
}

/// `containsStringKey(ACTUAL_TEXT, ..)`: in the marked content or in the
/// structure element it belongs to.
fn contains_actual_text(
    marked_content: &MarkedContent,
    access: &StructureElementAccessObject,
    context: &ValidationContext,
) -> Result<bool> {
    match marked_content.actual_text {
        ActualText::Present => return Ok(true),
        ActualText::Reference => return Err(reference_error()),
        ActualText::Missing => {}
    }
    let Some(parent_tree) = context
        .pd_document
        .struct_tree_root()
        .and_then(|root| root.parent_tree())
    else {
        return Ok(false);
    };
    let element = access.structure_element(parent_tree, marked_content.mcid)?;
    Ok(element
        .and_then(|element| element.key("ActualText"))
        .is_some_and(|text| text.cos_type() == CosType::String))
}

pub(crate) type ActualTextCheck = Rc<dyn Fn(&mut ValidationContext) -> ModelResult<bool>>;

pub(super) fn actual_text_check(
    marked_content: Option<MarkedContent>,
    access: Rc<StructureElementAccessObject>,
) -> ActualTextCheck {
    Rc::new(move |context| match &marked_content {
        Some(marked_content) => Ok(contains_actual_text(marked_content, &access, context)?),
        None => Ok(false),
    })
}
