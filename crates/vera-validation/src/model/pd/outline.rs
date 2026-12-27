// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/pd/GFPDOutline.java, OutlinesHelper.java

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use vera_parser::java::JavaHashMap;
use vera_parser::limits::{Budget, Memory};

use super::super::common::{optional_link, unknown_link};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value, cos};
use super::action::action_object;
use super::{destination_link, object_property, string_entry};
use crate::pd::catalog::PdCatalog;
use crate::pd::outline::PdOutlineItem;

const OUTLINE: &str = "PDOutline";
/// Estimated bytes of an item.
const ITEM_BYTES: usize = 400;

/// All items of the outline in the order of a Java `HashMap`. Items that are
/// direct objects have no ID, only the last one of them counts.
pub(super) fn outlines(catalog: &PdCatalog, budget: &Arc<Budget>) -> Links {
    let memory = Memory::new(budget);
    let first = catalog.outlines().and_then(|outlines| outlines.first());
    let mut pending: VecDeque<PdOutlineItem> = first.into_iter().collect();
    let mut items: JavaHashMap<OutlineId, PdOutlineItem> = JavaHashMap::new();
    while let Some(item) = pending.pop_front() {
        budget.steps(1)?;
        memory.grow_to((pending.len() + items.len()) * ITEM_BYTES)?;
        for other in [item.next(), item.first()].into_iter().flatten() {
            if !items.contains_key(&OutlineId::of(&other)) {
                pending.push_back(other);
            }
        }
        items.insert(OutlineId::of(&item), item);
    }
    Ok(items
        .iter()
        .map(|(id, item)| {
            Some(Rc::new(Outline {
                id: id.0.clone(),
                item: item.clone(),
            }) as Object)
        })
        .collect())
}

#[derive(Clone, PartialEq, Eq)]
struct OutlineId(Option<String>);

impl OutlineId {
    fn of(item: &PdOutlineItem) -> Self {
        let key = item.object().reference_key();
        OutlineId(key.map(|key| format!("outline {} {}", key.number, key.generation)))
    }
}

impl vera_parser::java::JavaHash for OutlineId {
    /// 0 for a null key
    fn java_hash(&self) -> i32 {
        self.0.as_ref().map_or(0, |id| id.java_hash())
    }

    fn java_compare(&self, other: &Self) -> std::cmp::Ordering {
        self.0.cmp(&other.0)
    }
}

struct Outline {
    id: Option<String>,
    item: PdOutlineItem,
}

impl ModelObject<ValidationContext> for Outline {
    fn object_type(&self) -> &'static str {
        OUTLINE
    }

    fn id(&self) -> Option<String> {
        self.id.clone()
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        object_property(OUTLINE, self.item.object(), name)
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "A" => optional_link(self.item.action().map(action_object)),
            "Title" => {
                let title = string_entry(self.item.object(), "Title");
                optional_link(title.and_then(|title| title.as_string().map(cos::text_string)))
            }
            "Dest" => destination_link(self.item.object()),
            _ => unknown_link(OUTLINE, name),
        }
    }
}
