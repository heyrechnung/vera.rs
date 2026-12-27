// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDDeviceN.java

use std::collections::HashSet;

use vera_parser::cos::{CosObject, CosType, Name};
use vera_parser::{Error, Result};

use super::color_space::{color_space_object, number_of_components};
use super::function::function_object;
use crate::model::common::{object_id, optional_link, unknown_link, unknown_property};
use crate::model::{Links, ModelObject, ModelResult, ValidationContext, Value, cos};
use crate::pd::color::{PdColorSpace, PdColorSpaceKind, PdDeviceN};

const TYPE: &str = "PDDeviceN";

pub(super) struct DeviceN {
    color_space: PdColorSpace,
    device_n: PdDeviceN,
    are_colorants_present: bool,
}

impl DeviceN {
    pub fn new(color_space: &PdColorSpace, device_n: &PdDeviceN) -> Result<Self> {
        Ok(DeviceN {
            color_space: color_space.clone(),
            device_n: device_n.clone(),
            are_colorants_present: are_colorants_present(device_n)?,
        })
    }
}

/// Every name has to be in `Colorants` or in the components of `Process`,
/// except for `None` and the four process colorants.
fn are_colorants_present(device_n: &PdDeviceN) -> Result<bool> {
    let attributes = device_n.attributes();
    let mut known = HashSet::new();
    if attributes.cos_type() == CosType::Dictionary {
        let colorants = attributes.key("Colorants").unwrap_or_default();
        if colorants.cos_type() == CosType::Dictionary {
            known.extend(colorants.key_set().unwrap_or_default());
        }
        known.extend(process_components(&attributes)?);
    }
    Ok(device_n.names().iter().all(|colorant| {
        colorant.name().is_some_and(|name| {
            matches!(
                name.as_bytes(),
                b"None" | b"Cyan" | b"Magenta" | b"Yellow" | b"Black"
            ) || known.contains(&name)
        })
    }))
}

fn process_components(attributes: &CosObject) -> Result<Vec<Name>> {
    let process = attributes.key("Process").unwrap_or_default();
    if process.is_empty() {
        return Ok(Vec::new());
    }
    let Some(components) = process.key("Components") else {
        return Err(Error::runtime(
            "NullPointerException: Process of a DeviceN color space is not a dictionary",
        ));
    };
    let components = components.direct_base();
    let items = components.as_array().map_or(&[][..], |array| array.items());
    Ok(items.iter().filter_map(CosObject::name).collect())
}

impl ModelObject<ValidationContext> for DeviceN {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn id(&self) -> Option<String> {
        object_id(&self.color_space.object(), TYPE)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "nrComponents" => number_of_components(&self.color_space),
            "areColorantsPresent" => Ok(Value::Boolean(self.are_colorants_present)),
            _ => unknown_property(TYPE, name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "alternate" => {
                let alternate = self.device_n.alternate_space(&mut context.caches)?;
                optional_link(color_space_object(alternate.as_ref(), context)?)
            }
            "colorantNames" => Ok(self
                .device_n
                .names()
                .iter()
                .filter_map(CosObject::name)
                .map(|colorant| Some(cos::unicode_name(&colorant)))
                .collect()),
            "Colorants" => {
                let colorants = self.device_n.colorants(&mut context.caches)?;
                let is_separation = |colorant: &PdColorSpace| {
                    matches!(colorant.kind(), PdColorSpaceKind::Separation(_))
                };
                let separations = colorants.iter().flatten().filter(|c| is_separation(c));
                separations
                    .map(|colorant| color_space_object(Some(colorant), context))
                    .collect()
            }
            "processColor" => match self.device_n.process_color_space(&mut context.caches)? {
                Some(process) => Ok(vec![color_space_object(Some(&process), context)?]),
                None => Ok(Vec::new()),
            },
            "tintTransform" => optional_link(self.device_n.tint_transform()?.map(function_object)),
            _ => unknown_link(TYPE, name),
        }
    }
}
