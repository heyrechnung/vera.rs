// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDCatalog.java,
// pd/PDNamesDictionary.java

use vera_parser::cos::{CosObject, CosType};

use super::action::{ActionTrigger, PdAction, PdAdditionalActions};
use super::document::{dictionary_based_key, typed_key};
use super::form::PdAcroForm;
use super::metadata::PdMetadata;
use super::name_tree::PdNameTreeNode;
use super::optional_content::PdOptionalContentProperties;
use super::outline::PdOutlineDictionary;
use super::output_intent::{PdOutputIntent, output_intents};
use super::structure::PdStructTreeRoot;

#[derive(Debug, Clone)]
pub struct PdCatalog {
    object: CosObject,
}

impl PdCatalog {
    pub fn new(object: CosObject) -> Self {
        PdCatalog { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// Any stream, see [`PdMetadata::is_metadata_object`].
    pub fn metadata(&self) -> Option<PdMetadata> {
        typed_key(&self.object, "Metadata", CosType::Stream).map(PdMetadata::new)
    }

    /// Reads the parent tree again on every call,
    /// [`super::document::PdDocument::struct_tree_root`] keeps it.
    pub fn struct_tree_root(&self) -> Option<PdStructTreeRoot> {
        typed_key(&self.object, "StructTreeRoot", CosType::Dictionary).map(PdStructTreeRoot::new)
    }

    pub fn output_intents(&self) -> Vec<PdOutputIntent> {
        output_intents(&self.object)
    }

    pub fn oc_properties(&self) -> Option<PdOptionalContentProperties> {
        typed_key(&self.object, "OCProperties", CosType::Dictionary)
            .map(PdOptionalContentProperties::new)
    }

    pub fn outlines(&self) -> Option<PdOutlineDictionary> {
        dictionary_based_key(&self.object, "Outlines").map(PdOutlineDictionary::new)
    }

    pub fn open_action(&self) -> Option<PdAction> {
        typed_key(&self.object, "OpenAction", CosType::Dictionary).map(PdAction::new)
    }

    pub fn additional_actions(&self) -> Option<PdAdditionalActions> {
        typed_key(&self.object, "AA", CosType::Dictionary)
            .map(|object| PdAdditionalActions::new(object, ActionTrigger::Catalog))
    }

    pub fn acro_form(&self) -> Option<PdAcroForm> {
        dictionary_based_key(&self.object, "AcroForm").map(PdAcroForm::new)
    }

    /// `getNamesDictionary().getEmbeddedFiles()`
    pub fn embedded_files(&self) -> Option<PdNameTreeNode> {
        let names = typed_key(&self.object, "Names", CosType::Dictionary)?;
        typed_key(&names, "EmbeddedFiles", CosType::Dictionary).map(PdNameTreeNode::new)
    }

    pub fn version(&self) -> Option<String> {
        self.object.name_key_string_value("Version")
    }
}
