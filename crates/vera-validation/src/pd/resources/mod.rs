// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDResources.java

mod caches;
mod handler;

pub use caches::PdCaches;
pub use handler::PdResourcesHandler;

use vera_parser::Result;
use vera_parser::cos::{CosObject, CosType, Name};

use super::color::{PdColorSpace, PdColorSpaceKind, color_space, default_color_space_name};
use super::ext_g_state::PdExtGState;
use super::font::{FontCaches, PdFont};
use super::image::PdXObject;
use super::pattern::PdShading;

/// Identity of a `PDResources` object in Java, which holds its own caches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourcesId(u64);

/// `PDResources`. What was looked up is kept in [`PdCaches`] under the ID, so
/// clones share it and a second `new` for the same dictionary does not.
#[derive(Debug, Clone)]
pub struct PdResources {
    id: ResourcesId,
    object: CosObject,
}

impl PdResources {
    pub fn new(object: CosObject, caches: &mut PdCaches) -> Self {
        PdResources {
            id: ResourcesId(caches.next_id()),
            object,
        }
    }

    pub fn id(&self) -> ResourcesId {
        self.id
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    fn resource(&self, category: &str, name: impl AsRef<[u8]>) -> Option<CosObject> {
        self.object.key(category)?.key(name)
    }

    /// `getColorSpace(ASAtom, boolean)`. A name that is not in the resources is
    /// resolved itself. The cache ignores `is_default`: the first call decides.
    pub fn color_space(
        &self,
        name: &Name,
        is_default: bool,
        caches: &mut PdCaches,
    ) -> Result<Option<PdColorSpace>> {
        let key = (self.id, name.clone());
        if let Some(cached) = caches.color_spaces.get(&key) {
            return Ok(cached.clone());
        }
        let base = self
            .resource("ColorSpace", name)
            .filter(|base| !base.is_empty())
            .unwrap_or_else(|| name.clone().into());
        let result = color_space(Some(&base), Some(self), is_default, caches)?;
        caches.color_spaces.insert(key, result.clone());
        Ok(result)
    }

    /// `getDefaultColorSpace`
    pub fn default_color_space(
        &self,
        name: &Name,
        caches: &mut PdCaches,
    ) -> Result<Option<PdColorSpace>> {
        match default_color_space_name(Some(self), name) {
            Some(default_name) => self.color_space(&default_name.into(), true, caches),
            None => Ok(None),
        }
    }

    pub fn has_color_space(&self, name: impl AsRef<[u8]>) -> bool {
        self.resource("ColorSpace", name)
            .is_some_and(|base| !base.is_empty())
    }

    /// The result is always a [`PdColorSpaceKind::Pattern`]. Default color
    /// spaces do not apply inside.
    pub fn pattern(&self, name: &Name, caches: &mut PdCaches) -> Result<Option<PdColorSpace>> {
        let key = (self.id, name.clone());
        if let Some(cached) = caches.patterns.get(&key) {
            return Ok(cached.clone());
        }
        let base = self.resource("Pattern", name);
        let pattern = color_space(base.as_ref(), None, false, caches)?
            .filter(|pattern| matches!(pattern.kind(), PdColorSpaceKind::Pattern(_)));
        caches.patterns.insert(key, pattern.clone());
        Ok(pattern)
    }

    pub fn shading(&self, name: &Name) -> Option<PdShading> {
        self.resource("Shading", name)
            .filter(|shading| !shading.is_empty())
            .map(|shading| PdShading::new(shading, Some(self.clone())))
    }

    pub fn x_object(&self, name: &Name, caches: &mut PdCaches) -> Result<Option<PdXObject>> {
        let key = (self.id, name.clone());
        if let Some(cached) = caches.x_objects.get(&key) {
            return Ok(cached.clone());
        }
        let object = self.resource("XObject", name);
        let x_object = PdXObject::create(object.as_ref(), Some(self), caches)?;
        caches.x_objects.insert(key, x_object.clone());
        Ok(x_object)
    }

    pub fn ext_g_state(&self, name: &Name) -> Option<PdExtGState> {
        self.resource("ExtGState", name)
            .filter(|state| !state.is_empty())
            .map(PdExtGState::new)
    }

    /// `getFont(ASAtom)`: the same object for each call with one name.
    pub fn font(&self, name: &Name, caches: &mut FontCaches) -> Result<Option<PdFont>> {
        caches.resource_font(self.id, name, || self.resource("Font", name))
    }

    pub fn properties(&self, name: &Name) -> Option<CosObject> {
        self.resource("Properties", name)
            .filter(|properties| !properties.is_empty())
    }

    pub fn ext_g_state_names(&self) -> Vec<Name> {
        self.names("ExtGState")
    }

    pub fn color_space_names(&self) -> Vec<Name> {
        self.names("ColorSpace")
    }

    pub fn pattern_names(&self) -> Vec<Name> {
        self.names("Pattern")
    }

    pub fn x_object_names(&self) -> Vec<Name> {
        self.names("XObject")
    }

    pub fn font_names(&self) -> Vec<Name> {
        self.names("Font")
    }

    fn names(&self, category: &str) -> Vec<Name> {
        self.object
            .key(category)
            .filter(|names| names.cos_type() == CosType::Dictionary)
            .and_then(|names| names.key_set())
            .unwrap_or_default()
    }
}
