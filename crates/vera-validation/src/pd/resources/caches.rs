// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>

use std::collections::HashMap;
use std::sync::Arc;

use vera_parser::cos::{CosDictionary, CosKey, CosObject, Name};
use vera_parser::java::JavaHashMap;
use vera_parser::limits::Budget;
use vera_parser::{Error, Result};

use super::{PdResources, PdResourcesHandler, ResourcesId};
use crate::pd::color::{IccProfileStream, PdColorSpace};
use crate::pd::image::PdXObject;

type ResourceMap<T> = HashMap<(ResourcesId, Name), Option<T>>;

/// Names in the order of `HashSet<ASAtom>`.
pub(super) type NameSet = JavaHashMap<Name, ()>;

/// Objects shared within the validation of one document. An embedded document
/// needs its own.
#[derive(Debug)]
pub struct PdCaches {
    last_id: u64,
    depth: usize,
    max_depth: usize,
    pub(super) color_spaces: ResourceMap<PdColorSpace>,
    pub(super) patterns: ResourceMap<PdColorSpace>,
    pub(super) x_objects: ResourceMap<PdXObject>,
    icc_profiles: HashMap<CosKey, IccProfileStream>,
    /// Both by the ID of a [`PdResourcesHandler`].
    pub(super) undefined_names: HashMap<u64, NameSet>,
    pub(super) inherited_names: HashMap<u64, NameSet>,
    empty_handler: Option<PdResourcesHandler>,
}

impl PdCaches {
    pub fn new(budget: &Arc<Budget>) -> Self {
        PdCaches {
            last_id: PdColorSpace::FIRST_FREE_ID,
            depth: 0,
            max_depth: budget.limits().max_depth,
            color_spaces: HashMap::new(),
            patterns: HashMap::new(),
            x_objects: HashMap::new(),
            icc_profiles: HashMap::new(),
            undefined_names: HashMap::new(),
            inherited_names: HashMap::new(),
            empty_handler: None,
        }
    }

    pub(in crate::pd) fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    /// Runs one step of resolving a color space.
    pub(in crate::pd) fn nested<T>(
        &mut self,
        resolve: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        if self.depth >= self.max_depth {
            return Err(Error::Limit("nesting of color spaces"));
        }
        self.depth += 1;
        let result = resolve(self);
        self.depth -= 1;
        result
    }

    /// `PDResourcesHandler.EMPTY`
    pub fn empty_handler(&mut self) -> PdResourcesHandler {
        if let Some(handler) = &self.empty_handler {
            return handler.clone();
        }
        let resources = PdResources::new(CosDictionary::new().into(), self);
        let handler = PdResourcesHandler::for_page(Some(resources), false, self);
        self.empty_handler.insert(handler).clone()
    }

    /// `new ICCProfile(stream)`. A profile given as a reference is read once.
    pub fn icc_profile(&mut self, stream: &CosObject) -> Result<IccProfileStream> {
        let Some(key) = stream.reference_key() else {
            return IccProfileStream::new(stream);
        };
        if let Some(profile) = self.icc_profiles.get(&key) {
            return Ok(profile.clone());
        }
        let profile = IccProfileStream::new(stream)?;
        self.icc_profiles.insert(key, profile.clone());
        Ok(profile)
    }
}
