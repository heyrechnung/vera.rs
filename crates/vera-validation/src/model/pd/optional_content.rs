// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/pd/{GFPDOCProperties, GFPDOCConfig}.java

use std::collections::HashSet;
use std::rc::Rc;

use vera_parser::Error;
use vera_parser::cos::{CosArray, CosObject, CosType};
use vera_parser::java::compare_strings;
use vera_parser::limits::Budget;

use super::super::common::{link, object_id, unknown_link};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use super::object_property;
use crate::pd::optional_content::PdOptionalContentProperties;

const PROPERTIES: &str = "PDOCProperties";
const CONFIG: &str = "PDOCConfig";

pub(super) fn optional_content_object(properties: PdOptionalContentProperties) -> Object {
    Rc::new(Properties(properties))
}

struct Properties(PdOptionalContentProperties);

impl Properties {
    /// The entry `D`, empty if it is no dictionary.
    fn default_config(&self) -> CosObject {
        let config = self.0.object().key("D").unwrap_or_default();
        match config.cos_type() {
            CosType::Dictionary => config,
            _ => CosObject::empty(),
        }
    }

    fn config_objects(&self) -> Vec<Option<Object>> {
        let configs = self.0.object().key("Configs").unwrap_or_default();
        let configs = configs.direct_base();
        let group_names: Rc<[String]> = self.0.group_names().into();
        let mut names = HashSet::new();
        names.extend(self.default_config().string_key("Name"));
        let items = configs.as_array().map_or(&[][..], CosArray::items);
        items
            .iter()
            .filter(|config| config.cos_type() == CosType::Dictionary)
            .map(|config| {
                let is_new = config
                    .string_key("Name")
                    .is_none_or(|name| names.insert(name));
                Some(Rc::new(Config {
                    object: config.clone(),
                    group_names: Rc::clone(&group_names),
                    has_duplicate_name: !is_new,
                }) as Object)
            })
            .collect()
    }
}

impl ModelObject<ValidationContext> for Properties {
    fn object_type(&self) -> &'static str {
        PROPERTIES
    }

    fn id(&self) -> Option<String> {
        object_id(self.0.object(), PROPERTIES)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        object_property(PROPERTIES, self.0.object(), name)
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "D" => {
                let object = self.default_config();
                if object.is_empty() {
                    return Ok(Vec::new());
                }
                link(Rc::new(Config {
                    object,
                    group_names: self.0.group_names().into(),
                    has_duplicate_name: false,
                }))
            }
            "Configs" => Ok(self.config_objects()),
            _ => unknown_link(PROPERTIES, name),
        }
    }
}

struct Config {
    object: CosObject,
    group_names: Rc<[String]>,
    has_duplicate_name: bool,
}

impl Config {
    fn usage_events(&self) -> Option<String> {
        let usage = self.object.key("AS").filter(|usage| !usage.is_empty())?;
        let usage = usage.direct_base();
        let items = usage.as_array().map_or(&[][..], CosArray::items);
        Some(
            items
                .iter()
                .filter(|item| item.cos_type() == CosType::Dictionary)
                .filter_map(|item| item.name_key_string_value("Event"))
                .collect(),
        )
    }

    fn groups_not_in_order(&self, budget: &Budget) -> Result<Option<String>, Error> {
        let order = self.object.key("Order").unwrap_or_default().direct_base();
        if order.as_array().is_none() {
            return Ok(None);
        }
        let ordered = ordered_names(order, budget)?;
        let names = self.group_names.iter().map(String::as_str);
        let mut missing: Vec<&str> = names.filter(|name| !ordered.contains(*name)).collect();
        missing.sort_by(|a, b| compare_strings(a, b));
        missing.dedup();
        Ok((!missing.is_empty()).then(|| missing.join(",")))
    }
}

/// Names of all groups in nested arrays.
fn ordered_names(order: CosObject, budget: &Budget) -> Result<HashSet<String>, Error> {
    let mut names = HashSet::new();
    let mut open = vec![(order, 0)];
    while let Some((array, depth)) = open.pop() {
        if depth > budget.limits().max_tree_depth {
            return Err(Error::Limit("depth of Order"));
        }
        let items = array.as_array().map_or(&[][..], CosArray::items);
        budget.steps(items.len() as u64)?;
        for item in items {
            let item = item.direct_base();
            match item.cos_type() {
                CosType::Array => open.push((item, depth + 1)),
                CosType::Dictionary => names.extend(item.string_key("Name")),
                _ => {}
            }
        }
    }
    Ok(names)
}

impl ModelObject<ValidationContext> for Config {
    fn object_type(&self) -> &'static str {
        CONFIG
    }

    fn id(&self) -> Option<String> {
        object_id(&self.object, CONFIG)
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "Name" => Ok(self.object.string_key("Name").into()),
            "hasDuplicateName" => Ok(self.has_duplicate_name.into()),
            "AS" => Ok(self.usage_events().into()),
            "OCGsNotContainedInOrder" => {
                Ok(self.groups_not_in_order(context.document.budget())?.into())
            }
            _ => object_property(CONFIG, &self.object, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(CONFIG, name)
    }
}
