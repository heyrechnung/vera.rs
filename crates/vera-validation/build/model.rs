// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub struct ModelType {
    super_types: Vec<String>,
    links: Vec<String>,
    /// Own properties first, then those of the super types.
    pub properties: Vec<String>,
    used: BTreeSet<String>,
}

pub struct ModelTypes(BTreeMap<String, ModelType>);

pub fn read(source: &str) -> ModelTypes {
    let split = |list: &str| -> Vec<String> {
        list.split(',')
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let mut types = BTreeMap::new();
    for line in source.lines().filter(|line| !line.starts_with('#')) {
        let columns: Vec<&str> = line.split('\t').collect();
        let [name, super_types, links, properties] = columns[..] else {
            panic!("malformed line in model.tsv: {line}");
        };
        let properties = split(properties)
            .into_iter()
            .map(|p| p.split_once(':').expect("property type").0.to_owned())
            .collect();
        types.insert(
            name.to_owned(),
            ModelType {
                super_types: split(super_types),
                links: split(links),
                properties,
                used: BTreeSet::new(),
            },
        );
    }
    ModelTypes(types)
}

impl ModelTypes {
    pub fn get(&self, name: &str) -> &ModelType {
        self.0
            .get(name)
            .unwrap_or_else(|| panic!("unknown model type {name}"))
    }

    /// Records that an expression for `name`, and so for its sub types, reads `property`.
    pub fn mark_used(&mut self, name: &str, property: &str) {
        for (type_name, model_type) in &mut self.0 {
            if type_name == name || model_type.super_types.iter().any(|s| s == name) {
                model_type.used.insert(property.to_owned());
            }
        }
    }

    pub fn to_rust(&self) -> String {
        let mut out = format!("static MODEL_TYPES: [ModelType; {}] = [\n", self.0.len());
        for (name, model_type) in &self.0 {
            let used: Vec<&String> = model_type
                .properties
                .iter()
                .filter(|p| model_type.used.contains(*p))
                .collect();
            writeln!(
                out,
                "ModelType {{ name: {name:?}, super_types: &{:?}, links: &{:?}, properties: &{used:?} }},",
                model_type.super_types, model_type.links
            )
            .expect("write to string");
        }
        out.push_str("];\n");
        out
    }
}
