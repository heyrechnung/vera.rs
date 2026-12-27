// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model StaticContainers.java

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use vera_parser::Result;
use vera_parser::cos::{CosKey, CosObject, CosValue};
use vera_parser::limits::Budget;

use super::char_procs::{GlyphDescriptions, PaintedPath};
use crate::model::Object;
use crate::pd::color::{ColorSpaceId, PdColorSpace, PdSeparation};

/// The separations of one colorant in the order they were found.
#[derive(Default)]
pub(in crate::model) struct SeparationGroup {
    pub members: Vec<(ColorSpaceId, PdSeparation)>,
    /// How many members are known to equal the first one, in both directions.
    pub equal_to_first: usize,
}

/// What the objects of the page content share during one validation.
#[derive(Default)]
pub struct ContentState {
    budget: Arc<Budget>,
    nesting: usize,
    /// `transparencyVisitedContentStreams`: the streams being read. A stream
    /// that could not be read stays in the list.
    pub(super) open_streams: Vec<CosKey>,
    current_transparency_color_space: Option<PdColorSpace>,
    pub(in crate::model) color_spaces: HashMap<(ColorSpaceId, i32, bool), Object>,
    pub(in crate::model) separations: HashMap<Option<String>, SeparationGroup>,
    pub(in crate::model) inconsistent_separations: HashSet<Option<String>>,
    /// By the address of the dictionary `CharProcs`, which the entry keeps.
    pub(super) glyph_descriptions: HashMap<usize, (CosObject, Rc<GlyphDescriptions>)>,
    /// What each glyph description paints, `None` if it does more than that.
    pub(super) plain_glyphs: HashMap<CosKey, Option<PaintedPath>>,
    last_properties_id: u64,
    /// Property dictionaries by address. The object keeps the address in use.
    shared_properties: HashMap<usize, (u64, CosObject)>,
}

impl ContentState {
    pub fn new(budget: &Arc<Budget>) -> Self {
        ContentState {
            budget: Arc::clone(budget),
            ..Self::default()
        }
    }

    pub fn current_transparency_color_space(&self) -> Option<&PdColorSpace> {
        self.current_transparency_color_space.as_ref()
    }

    pub fn set_current_transparency_color_space(&mut self, color_space: Option<PdColorSpace>) {
        self.current_transparency_color_space = color_space;
    }

    /// Called before the content of a page or of the annotations is read.
    pub fn clear_open_streams(&mut self) {
        self.open_streams.clear();
    }

    pub(super) fn enter_stream(&mut self) -> Result<()> {
        if self.nesting >= self.budget.limits().max_content_depth {
            return Err(self.budget.limit("nesting of content streams"));
        }
        self.nesting += 1;
        Ok(())
    }

    pub(super) fn leave_stream(&mut self) {
        self.nesting -= 1;
    }

    /// `hashCode()` of a property dictionary, but never the same for two
    /// dictionaries. `is_shared` is true for one from the resources.
    pub(super) fn properties_id(&mut self, properties: &CosObject, is_shared: bool) -> u64 {
        let address = match properties.value() {
            CosValue::Dictionary(dictionary) if is_shared => Arc::as_ptr(dictionary).addr(),
            _ => return self.next_properties_id(),
        };
        if let Some((id, _)) = self.shared_properties.get(&address) {
            return *id;
        }
        let id = self.next_properties_id();
        self.shared_properties
            .insert(address, (id, properties.clone()));
        id
    }

    fn next_properties_id(&mut self) -> u64 {
        self.last_properties_id += 1;
        self.last_properties_id
    }
}
