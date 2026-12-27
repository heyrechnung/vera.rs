// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/patterns/*.java

use std::sync::Arc;

use vera_parser::Result;
use vera_parser::cos::{CosDictionary, CosObject, CosType, Name};

use super::color::{PdColorSpace, color_space};
use super::ext_g_state::PdExtGState;
use super::resources::{PdCaches, PdResources};

/// `PDPattern`
#[derive(Debug, Clone)]
pub enum PdPattern {
    /// The color space `Pattern` without a certain pattern.
    Unspecified {
        underlying: Option<Arc<PdColorSpace>>,
    },
    Tiling(PdTilingPattern),
    Shading(PdShadingPattern),
}

impl PdPattern {
    pub fn object(&self) -> CosObject {
        match self {
            PdPattern::Unspecified { .. } => Name::from("Pattern").into(),
            PdPattern::Tiling(pattern) => pattern.object.clone(),
            PdPattern::Shading(pattern) => pattern.object.clone(),
        }
    }

    pub fn underlying_color_space(&self) -> Option<&PdColorSpace> {
        match self {
            PdPattern::Unspecified { underlying } => underlying.as_deref(),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PdTilingPattern {
    object: CosObject,
}

impl PdTilingPattern {
    pub(super) fn new(object: CosObject) -> Self {
        PdTilingPattern { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// `getContents()`: the pattern is its own content stream.
    pub fn contents(&self) -> &CosObject {
        &self.object
    }

    pub fn paint_type(&self) -> Option<i64> {
        self.object.integer_key("PaintType")
    }

    pub fn is_uncolored(&self) -> bool {
        self.paint_type() == Some(2)
    }

    pub fn resources(&self, caches: &mut PdCaches) -> PdResources {
        own_resources(&self.object, caches)
    }
}

/// `getResources()` of a form or tiling pattern: never missing, and new with
/// every call.
pub(super) fn own_resources(object: &CosObject, caches: &mut PdCaches) -> PdResources {
    let resources = object
        .key("Resources")
        .filter(|resources| resources.cos_type() == CosType::Dictionary)
        .unwrap_or_else(|| CosDictionary::new().into());
    PdResources::new(resources, caches)
}

#[derive(Debug, Clone)]
pub struct PdShadingPattern {
    object: CosObject,
    resources: Option<PdResources>,
}

impl PdShadingPattern {
    pub(super) fn new(object: CosObject, resources: Option<PdResources>) -> Self {
        PdShadingPattern { object, resources }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn shading(&self) -> Option<PdShading> {
        let shading = self.object.key("Shading")?;
        shading
            .cos_type()
            .is_dictionary_based()
            .then(|| PdShading::new(shading, self.resources.clone()))
    }

    pub fn ext_g_state(&self) -> Option<PdExtGState> {
        let state = self.object.key("ExtGState")?;
        (state.cos_type() == CosType::Dictionary).then(|| PdExtGState::new(state))
    }
}

#[derive(Debug, Clone)]
pub struct PdShading {
    object: CosObject,
    resources: Option<PdResources>,
}

impl PdShading {
    pub(super) fn new(object: CosObject, resources: Option<PdResources>) -> Self {
        PdShading { object, resources }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn color_space(&self, caches: &mut PdCaches) -> Result<Option<PdColorSpace>> {
        color_space(
            self.object.key("ColorSpace").as_ref(),
            self.resources.as_ref(),
            false,
            caches,
        )
    }
}
