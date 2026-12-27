// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDPage.java

use std::collections::HashSet;
use std::sync::Arc;

use vera_parser::cos::{CosObject, CosType};
use vera_parser::{Error, Result};

use super::action::{ActionTrigger, PdAdditionalActions};
use super::annotation::PdAnnotation;
use super::document::{array_items, typed_key};
use super::output_intent::{PdOutputIntent, output_intents};
use super::page_tree::ParentChanges;

/// `PdDocument::pages` hands out the same `Arc` for the same node of the page
/// tree.
#[derive(Debug)]
pub struct PdPage {
    object: CosObject,
    resources: Option<CosObject>,
    changes: Arc<ParentChanges>,
}

impl PdPage {
    pub(super) fn new(
        object: CosObject,
        resources: Option<CosObject>,
        changes: Arc<ParentChanges>,
    ) -> Self {
        PdPage {
            object,
            resources,
            changes,
        }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// The object behind `getResources()`: of the page or of the closest node
    /// of the page tree that has one, whatever its type.
    pub fn resources(&self) -> Option<&CosObject> {
        self.resources.as_ref()
    }

    pub fn is_inherited_resources(&self) -> bool {
        self.object.known_key("Resources") != Some(true)
    }

    /// `getContent()`: a stream or an array.
    pub fn content(&self) -> Option<CosObject> {
        self.object
            .key("Contents")
            .filter(|value| matches!(value.cos_type(), CosType::Stream | CosType::Array))
    }

    /// The object behind `getGroup()`.
    pub fn group(&self) -> Option<CosObject> {
        typed_key(&self.object, "Group", CosType::Dictionary)
    }

    pub fn output_intents(&self) -> Vec<PdOutputIntent> {
        output_intents(&self.object)
    }

    pub fn cos_media_box(&self) -> Result<Option<CosObject>> {
        self.inherited_cos_bbox("MediaBox")
    }

    pub fn cos_crop_box(&self) -> Result<Option<CosObject>> {
        self.inherited_cos_bbox("CropBox")
    }

    pub fn cos_bleed_box(&self) -> Option<CosObject> {
        self.cos_bbox("BleedBox")
    }

    pub fn cos_trim_box(&self) -> Option<CosObject> {
        self.cos_bbox("TrimBox")
    }

    pub fn cos_art_box(&self) -> Option<CosObject> {
        self.cos_bbox("ArtBox")
    }

    fn cos_bbox(&self, key: &str) -> Option<CosObject> {
        typed_key(&self.object, key, CosType::Array).map(|value| value.direct_base())
    }

    /// Follows `Parent`, not the page tree. The first value that is present
    /// ends the search even if it has the wrong type.
    fn inherited_cos_bbox(&self, key: &str) -> Result<Option<CosObject>> {
        let mut visited = HashSet::new();
        let mut current = self.object.clone();
        loop {
            if current
                .reference_key()
                .is_some_and(|key| !visited.insert(key))
            {
                return Err(Error::Limit("loop of Parent entries above a page"));
            }
            let object = self.changes.direct_base(&current);
            let Some(value) = object.key(key) else {
                return Ok(None);
            };
            if !value.is_empty() {
                let array = value.cos_type() == CosType::Array;
                return Ok(array.then(|| value.direct_base()));
            }
            current = object.key("Parent").unwrap_or_default();
        }
    }

    /// `getCOSPresSteps() != null`
    pub fn contains_pres_steps(&self) -> bool {
        self.object
            .key("PresSteps")
            .is_some_and(|value| !value.is_empty() && value.cos_type() != CosType::Null)
    }

    /// Only dictionaries count, a stream is skipped.
    pub fn annotations(&self) -> Vec<PdAnnotation> {
        array_items(&self.object, "Annots")
            .into_iter()
            .filter(|item| item.cos_type() == CosType::Dictionary)
            .map(PdAnnotation::new)
            .collect()
    }

    pub fn additional_actions(&self) -> Option<PdAdditionalActions> {
        typed_key(&self.object, "AA", CosType::Dictionary)
            .map(|object| PdAdditionalActions::new(object, ActionTrigger::Page))
    }
}
