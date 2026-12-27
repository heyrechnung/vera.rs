// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDResources.java

use std::rc::Rc;

use vera_parser::Result;
use vera_parser::cos::{CosObject, Name};

use crate::model::common::{object_id, unknown_link, unknown_property};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value, cos};
use crate::pd::color::PdColorSpaceKind;
use crate::pd::resources::PdResources;

const TYPE: &str = "PDResources";

struct Resources(PdResources);

pub(crate) fn resources_object(resources: PdResources) -> Object {
    Rc::new(Resources(resources))
}

impl Resources {
    /// `getResourcesNames()`: names of fonts, then of spot colorants.
    fn names(&self, context: &mut ValidationContext) -> Result<Vec<Name>> {
        let mut names = Vec::new();
        for font in self.0.font_names() {
            let font = self.0.font(&font, &mut context.fonts.caches)?;
            names.extend(font.and_then(|font| font.dictionary().name_key("BaseFont")));
        }
        for name in self.0.color_space_names() {
            let color_space = self.0.color_space(&name, false, &mut context.caches)?;
            match color_space.as_ref().map(|color_space| color_space.kind()) {
                Some(PdColorSpaceKind::Separation(separation)) => {
                    names.extend(separation.colorant_name().name());
                }
                Some(PdColorSpaceKind::DeviceN(device_n)) => {
                    names.extend(device_n.names().iter().filter_map(CosObject::name));
                }
                _ => {}
            }
        }
        Ok(names)
    }
}

impl ModelObject<ValidationContext> for Resources {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn id(&self) -> Option<String> {
        object_id(self.0.object(), TYPE)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        unknown_property(TYPE, name)
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "resourcesNames" => {
                let names = self.names(context)?;
                Ok(names
                    .iter()
                    .map(|name| Some(cos::unicode_name(name)))
                    .collect())
            }
            _ => unknown_link(TYPE, name),
        }
    }
}
