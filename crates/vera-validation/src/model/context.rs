// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFModelParser.java, StaticContainers.java

use std::rc::Rc;

use vera_parser::Document;
use vera_xmp::NamespaceRegistry;

use super::ModelRef;
use super::associated_files::AssociatedFiles;
use super::content::ContentState;
use super::cos;
use super::cos::EmbeddingDepth;
use super::font::{FontContext, FontState};
use super::metadata::MetadataState;
use super::xmp::FlavourContext;
use crate::Flavour;
use crate::pd::document::PdDocument;
use crate::pd::resources::PdCaches;
use crate::pd::structure::RoleMapHelper;

/// State of one validation of one document. Embedded documents get their own.
pub struct ValidationContext {
    pub flavour: Flavour,
    pub document: Document,
    pub pd_document: Rc<PdDocument>,
    pub caches: PdCaches,
    pub fonts: FontState<ValidationContext>,
    pub content: ContentState,
    pub metadata: MetadataState,
    pub role_map: RoleMapHelper,
    pub associated_files: AssociatedFiles,
    pub embedding_depth: EmbeddingDepth,
}

impl ValidationContext {
    pub fn new(
        flavour: Flavour,
        document: Document,
        pd_document: Rc<PdDocument>,
        namespaces: NamespaceRegistry,
        embedding_depth: EmbeddingDepth,
    ) -> Self {
        let budget = document.budget();
        let role_map = pd_document
            .struct_tree_root()
            .map(|root| root.role_map())
            .unwrap_or_default();
        ValidationContext {
            flavour,
            caches: PdCaches::new(budget),
            fonts: FontState::new(flavour, budget),
            content: ContentState::new(budget),
            metadata: MetadataState::new(namespaces, budget),
            role_map: RoleMapHelper::new(role_map),
            associated_files: AssociatedFiles::default(),
            embedding_depth,
            document,
            pd_document,
        }
    }
}

impl FlavourContext for ValidationContext {
    fn flavour(&self) -> Flavour {
        self.flavour
    }
}

impl FontContext for ValidationContext {
    fn fonts(&mut self) -> &mut FontState<Self> {
        &mut self.fonts
    }

    fn unicode_name(name: &str) -> ModelRef<Self> {
        cos::decoded_unicode_name(name)
    }
}
