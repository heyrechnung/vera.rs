// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDResourcesHandler.java

use std::collections::HashMap;

use vera_parser::Result;
use vera_parser::cos::{CosObject, Name};

use super::caches::NameSet;
use super::{PdCaches, PdResources};
use crate::pd::color::{PdColorSpace, PdColorSpaceKind, default_color_space_name};
use crate::pd::ext_g_state::PdExtGState;
use crate::pd::font::{FontCaches, PdFont};
use crate::pd::image::PdXObject;
use crate::pd::pattern::PdShading;

/// `PDResourcesHandler`: looks a name up in the resources of a form, pattern
/// or font, then in those of the page. Clones share the lists of undefined and
/// inherited names, which live in [`PdCaches`].
///
/// Where Java accepts a null name and returns null, callers skip the lookup.
#[derive(Debug, Clone)]
pub struct PdResourcesHandler {
    id: u64,
    page_resources: Option<PdResources>,
    has_inherited_resources: bool,
    object_resources: Option<PdResources>,
}

impl PdResourcesHandler {
    /// `getInstance(PDResources, boolean)`
    pub fn for_page(
        resources: Option<PdResources>,
        has_inherited_resources: bool,
        caches: &mut PdCaches,
    ) -> Self {
        PdResourcesHandler {
            id: caches.next_id(),
            page_resources: resources,
            has_inherited_resources,
            object_resources: None,
        }
    }

    /// `getInstance(PDResources, PDResources)`
    pub fn for_object(
        page_resources: Option<PdResources>,
        object_resources: PdResources,
        caches: &mut PdCaches,
    ) -> Self {
        PdResourcesHandler {
            id: caches.next_id(),
            page_resources,
            has_inherited_resources: false,
            object_resources: Some(object_resources),
        }
    }

    /// `getExtendedResources`: replaces the object resources, the lists of
    /// names start empty.
    pub fn extended_resources(&self, object_resources: PdResources, caches: &mut PdCaches) -> Self {
        Self::for_object(self.page_resources.clone(), object_resources, caches)
    }

    pub fn object_resources(&self) -> Option<&PdResources> {
        self.object_resources.as_ref()
    }

    pub fn page_resources(&self) -> Option<&PdResources> {
        self.page_resources.as_ref()
    }

    /// The result and whether it counts as inherited.
    fn find<T>(
        &self,
        mut lookup: impl FnMut(&PdResources) -> Result<Option<T>>,
    ) -> Result<Option<(T, bool)>> {
        let mut is_inherited = self.has_inherited_resources;
        if let Some(resources) = &self.object_resources {
            if let Some(found) = lookup(resources)? {
                return Ok(Some((found, false)));
            }
            is_inherited = true;
        }
        let Some(resources) = &self.page_resources else {
            return Ok(None);
        };
        Ok(lookup(resources)?.map(|found| (found, is_inherited)))
    }

    /// Records an undefined or inherited name.
    fn record<T>(&self, name: &Name, found: Option<(T, bool)>, caches: &mut PdCaches) -> Option<T> {
        match found {
            Some((found, is_inherited)) => {
                if is_inherited {
                    add_name(&mut caches.inherited_names, self.id, name);
                }
                Some(found)
            }
            None => {
                add_name(&mut caches.undefined_names, self.id, name);
                None
            }
        }
    }

    pub fn font(
        &self,
        name: &Name,
        caches: &mut PdCaches,
        font_caches: &mut FontCaches,
    ) -> Result<Option<PdFont>> {
        let found = self.find(|resources| resources.font(name, font_caches))?;
        Ok(self.record(name, found, caches))
    }

    /// `getColorSpace(ASAtom, boolean)`. With `check_undefined` a failed lookup
    /// is recorded. Default and device color spaces never count as inherited.
    pub fn color_space(
        &self,
        name: &Name,
        check_undefined: bool,
        caches: &mut PdCaches,
    ) -> Result<Option<PdColorSpace>> {
        let found = if self.is_default_color_space_used(name) {
            let resources = self
                .object_resources
                .as_ref()
                .or(self.page_resources.as_ref());
            let color_space = match resources {
                Some(resources) => resources.default_color_space(name, caches)?,
                None => None,
            };
            color_space.map(|color_space| (color_space, false))
        } else if self.object_resources.is_none() && self.page_resources.is_none() {
            let empty = caches.empty_handler();
            let found = empty.find(|resources| resources.color_space(name, false, caches))?;
            found.map(|(color_space, _)| (color_space, false))
        } else {
            let found = self.find(|resources| resources.color_space(name, false, caches))?;
            found.map(|(color_space, is_inherited)| {
                let is_device = matches!(
                    color_space.kind(),
                    PdColorSpaceKind::DeviceGray
                        | PdColorSpaceKind::DeviceRgb
                        | PdColorSpaceKind::DeviceCmyk
                );
                (color_space, is_inherited && !is_device)
            })
        };
        if found.is_none() && !check_undefined {
            return Ok(None);
        }
        Ok(self.record(name, found, caches))
    }

    pub fn pattern(&self, name: &Name, caches: &mut PdCaches) -> Result<Option<PdColorSpace>> {
        let found = self.find(|resources| resources.pattern(name, caches))?;
        Ok(self.record(name, found, caches))
    }

    pub fn shading(&self, name: &Name, caches: &mut PdCaches) -> Result<Option<PdShading>> {
        let found = self.find(|resources| Ok(resources.shading(name)))?;
        Ok(self.record(name, found, caches))
    }

    pub fn x_object(&self, name: &Name, caches: &mut PdCaches) -> Result<Option<PdXObject>> {
        let found = self.find(|resources| resources.x_object(name, caches))?;
        Ok(self.record(name, found, caches))
    }

    pub fn ext_g_state(&self, name: &Name, caches: &mut PdCaches) -> Result<Option<PdExtGState>> {
        let found = self.find(|resources| Ok(resources.ext_g_state(name)))?;
        Ok(self.record(name, found, caches))
    }

    pub fn properties(&self, name: &Name, caches: &mut PdCaches) -> Result<Option<CosObject>> {
        let found = self.find(|resources| Ok(resources.properties(name)))?;
        Ok(self.record(name, found, caches))
    }

    /// The page resources are ignored as soon as there are object resources.
    pub fn is_default_color_space_used(&self, name: &Name) -> bool {
        let resources = self
            .object_resources
            .as_ref()
            .or(self.page_resources.as_ref());
        default_color_space_name(resources, name).is_some()
    }

    /// `getUndefinedResourceNames()` in the order of the Java set.
    pub fn undefined_resource_names(&self, caches: &PdCaches) -> Vec<Name> {
        names(&caches.undefined_names, self.id)
    }

    /// `getInheritedResourceNames()` in the order of the Java set.
    pub fn inherited_resource_names(&self, caches: &PdCaches) -> Vec<Name> {
        names(&caches.inherited_names, self.id)
    }
}

fn add_name(sets: &mut HashMap<u64, NameSet>, id: u64, name: &Name) {
    sets.entry(id).or_default().insert(name.clone(), ());
}

fn names(sets: &HashMap<u64, NameSet>, id: u64) -> Vec<Name> {
    sets.get(&id)
        .map(|names| names.keys().cloned().collect())
        .unwrap_or_default()
}
