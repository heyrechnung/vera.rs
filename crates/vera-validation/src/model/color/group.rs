// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDGroup.java

use std::rc::Rc;

use vera_parser::cos::Name;

use super::color_space::optional_color_space;
use crate::model::common::{object_id, unknown_link, unknown_property};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use crate::pd::group::PdGroup;
use crate::pd::resources::PdResources;

const TYPE: &str = "PDGroup";

struct Group {
    group: PdGroup,
    resources: Option<PdResources>,
}

pub(crate) fn group_object(group: PdGroup, resources: Option<PdResources>) -> Object {
    Rc::new(Group { group, resources })
}

impl ModelObject<ValidationContext> for Group {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn id(&self) -> Option<String> {
        object_id(self.group.object(), TYPE)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "S" => Ok(self.group.subtype().as_ref().map(Name::value).into()),
            _ => unknown_property(TYPE, name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "colorSpace" => {
                let resources = self.resources.as_ref();
                let color_space = self.group.color_space(resources, &mut context.caches)?;
                optional_color_space(color_space.as_ref(), context)
            }
            _ => unknown_link(TYPE, name),
        }
    }
}
