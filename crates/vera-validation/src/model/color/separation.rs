// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDSeparation.java

use vera_parser::{Error, Result};

use super::color_space::color_space_object;
use super::function::function_object;
use crate::model::common::{object_id, optional_link, unknown_link, unknown_property};
use crate::model::{Links, ModelObject, ModelResult, ValidationContext, Value, cos};
use crate::pd::color::{ColorSpaceId, PdColorSpace, PdSeparation};

/// A comparison resolves the alternate color spaces.
const COMPARISON_STEPS: u64 = 10;
const TYPE: &str = "PDSeparation";

pub(super) struct Separation {
    color_space: PdColorSpace,
    separation: PdSeparation,
}

impl Separation {
    /// Every separation of the document is recorded under its colorant.
    pub fn new(
        color_space: &PdColorSpace,
        separation: &PdSeparation,
        context: &mut ValidationContext,
    ) -> Self {
        let known = context
            .content
            .separations
            .entry(separation.colorant_name().string())
            .or_default();
        known.members.push((color_space.id(), separation.clone()));
        Separation {
            color_space: color_space.clone(),
            separation: separation.clone(),
        }
    }

    /// `getareTintAndAlternateConsistent()`: compares with the separations of
    /// the same colorant found so far.
    fn is_consistent(&self, context: &mut ValidationContext) -> Result<bool> {
        let name = self.separation.colorant_name().string();
        if context.content.inconsistent_separations.contains(&name) {
            return Ok(false);
        }
        if let Ok(true) = are_all_equal(&name, context) {
            return Ok(true);
        }
        let mut index = 0;
        while let Some((id, other)) = member(&name, index, context) {
            index += 1;
            if id == self.color_space.id() {
                continue;
            }
            context.document.budget().steps(COMPARISON_STEPS)?;
            if !is_same(&other, &self.separation, context)? {
                context.content.inconsistent_separations.insert(name);
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn member(
    name: &Option<String>,
    index: usize,
    context: &ValidationContext,
) -> Option<(ColorSpaceId, PdSeparation)> {
    let group = context.content.separations.get(name)?;
    group.members.get(index).cloned()
}

/// Compares only with the first separation of the colorant. `equals` ignores
/// some entries of its second stream, so it counts only in both directions.
fn are_all_equal(name: &Option<String>, context: &mut ValidationContext) -> Result<bool> {
    let Some((_, first)) = member(name, 0, context) else {
        return Ok(true);
    };
    loop {
        let known = context.content.separations.get(name);
        let index = known.map_or(0, |group| group.equal_to_first).max(1);
        let Some((_, other)) = member(name, index, context) else {
            return Ok(true);
        };
        context.document.budget().steps(COMPARISON_STEPS)?;
        if !is_same(&first, &other, context)? || !is_same(&other, &first, context)? {
            return Ok(false);
        }
        if let Some(group) = context.content.separations.get_mut(name) {
            group.equal_to_first = index + 1;
        }
    }
}

fn is_same(
    other: &PdSeparation,
    current: &PdSeparation,
    context: &mut ValidationContext,
) -> Result<bool> {
    let mut alternate = |separation: &PdSeparation| {
        let alternate = separation.alternate(&mut context.caches)?;
        alternate
            .map(|alternate| alternate.object())
            .ok_or_else(|| {
                Error::runtime("NullPointerException: separation without an alternate color space")
            })
    };
    let other_alternate = alternate(other)?;
    let current_alternate = alternate(current)?;
    Ok(other_alternate.equals(&current_alternate)?
        && other
            .cos_tint_transform()
            .equals(&current.cos_tint_transform())?)
}

impl ModelObject<ValidationContext> for Separation {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn id(&self) -> Option<String> {
        object_id(&self.color_space.object(), TYPE)
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "nrComponents" => Ok(Some(1).into()),
            "name" => {
                let colorant = self.separation.colorant_name().name();
                Ok(colorant.map(|colorant| colorant.unicode_value()).into())
            }
            "areTintAndAlternateConsistent" => Ok(Value::Boolean(self.is_consistent(context)?)),
            _ => unknown_property(TYPE, name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "alternate" => {
                let alternate = self.separation.alternate(&mut context.caches)?;
                optional_link(color_space_object(alternate.as_ref(), context)?)
            }
            "colorantName" => {
                let colorant = self.separation.colorant_name().name();
                optional_link(colorant.map(|colorant| cos::unicode_name(&colorant)))
            }
            "tintTransform" => {
                optional_link(self.separation.tint_transform()?.map(function_object))
            }
            _ => unknown_link(TYPE, name),
        }
    }
}
