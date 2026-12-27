// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/tools/StaticResources.java

use std::collections::HashMap;
use std::sync::Arc;

use vera_parser::Result;
use vera_parser::cos::{CosObject, CosValue, Name};
use vera_parser::limits::{Budget, Memory};

use super::PdFont;
use super::cmap::CMapCache;
use super::program::{ProgramKey, SharedProgram};
use crate::PdfSpecification;
use crate::pd::resources::ResourcesId;

/// Estimated bytes of a font besides its program.
const FONT_BYTES: usize = 1000;

/// What the fonts of a document share. An embedded document needs its own.
#[derive(Debug)]
pub struct FontCaches {
    pub(super) specification: PdfSpecification,
    /// For everything in these caches.
    pub(crate) memory: Memory,
    pub(super) cmaps: CMapCache,
    pub(super) programs: HashMap<ProgramKey, SharedProgram>,
    fonts: HashMap<(ResourcesId, Name), Option<PdFont>>,
    /// Font dictionaries by address. The object keeps the address in use.
    dictionaries: HashMap<usize, (usize, CosObject)>,
}

impl FontCaches {
    /// `specification` is the PDF version the flavour is based on.
    pub fn new(specification: PdfSpecification, budget: &Arc<Budget>) -> Self {
        FontCaches {
            specification,
            memory: Memory::new(budget),
            cmaps: CMapCache::default(),
            programs: HashMap::new(),
            fonts: HashMap::new(),
            dictionaries: HashMap::new(),
        }
    }

    /// Stands for the `hashCode()` of a font dictionary, which Java takes from
    /// its identity.
    pub(super) fn dictionary_id(&mut self, dictionary: &CosObject) -> usize {
        let next_id = self.dictionaries.len() + 1;
        let address = match dictionary.value() {
            CosValue::Dictionary(dictionary) => Arc::as_ptr(dictionary).addr(),
            _ => 0,
        };
        self.dictionaries
            .entry(address)
            .or_insert_with(|| (next_id, dictionary.clone()))
            .0
    }

    /// `PDResources.getFont(ASAtom)`. `dictionary` looks
    /// the entry up.
    pub(in crate::pd) fn resource_font(
        &mut self,
        resources: ResourcesId,
        name: &Name,
        dictionary: impl FnOnce() -> Option<CosObject>,
    ) -> Result<Option<PdFont>> {
        let key = (resources, name.clone());
        if let Some(font) = self.fonts.get(&key) {
            return Ok(font.clone());
        }
        let font = match dictionary() {
            Some(dictionary) => PdFont::create(&dictionary, self)?,
            None => None,
        };
        self.memory.add(FONT_BYTES)?;
        self.fonts.insert(key, font.clone());
        Ok(font)
    }
}
