// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDDocument.java,
// pd/PDObject.java

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use vera_parser::cos::{CosKey, CosObject, CosType};
use vera_parser::limits::Budget;
use vera_parser::{Error, Result};

use super::catalog::PdCatalog;
use super::page::PdPage;
use super::page_tree::PdPageTree;
use super::structure::PdStructTreeRoot;

pub struct PdDocument {
    catalog: PdCatalog,
    page_tree: PdPageTree,
    struct_tree_root: OnceLock<Option<PdStructTreeRoot>>,
}

impl PdDocument {
    /// The constructor after the file has been parsed. `root` is the entry
    /// `Root` of the trailer.
    pub fn new(root: Option<CosObject>, budget: &Arc<Budget>) -> Result<Self> {
        // Java builds a catalog here if `root` is empty, but without pages
        let object = root.unwrap_or_default();
        let page_tree = PdPageTree::new(object.key("Pages").unwrap_or_default(), budget)?;
        if page_tree.page_count() == 0 {
            return Err(Error::io("Pages not found"));
        }
        Ok(PdDocument {
            catalog: PdCatalog::new(object),
            page_tree,
            struct_tree_root: OnceLock::new(),
        })
    }

    pub fn catalog(&self) -> &PdCatalog {
        &self.catalog
    }

    pub fn pages(&self) -> Result<Vec<Arc<PdPage>>> {
        self.page_tree.pages()
    }

    pub fn struct_tree_root(&self) -> Option<&PdStructTreeRoot> {
        self.struct_tree_root
            .get_or_init(|| self.catalog.struct_tree_root())
            .as_ref()
    }

    /// Indirect objects that Java changes while it reads the page tree: every
    /// node gets a `Parent` that names the node it was reached from. Rules on
    /// dictionaries see the changed objects.
    pub fn changed_objects(&self) -> &BTreeMap<CosKey, CosObject> {
        self.page_tree.changed_objects()
    }
}

/// The value of `key` if it has the type `cos_type`.
pub(super) fn typed_key(object: &CosObject, key: &str, cos_type: CosType) -> Option<CosObject> {
    object.key(key).filter(|value| value.cos_type() == cos_type)
}

/// The value of `key` if it is a dictionary or a stream.
pub(super) fn dictionary_based_key(object: &CosObject, key: &str) -> Option<CosObject> {
    object
        .key(key)
        .filter(|value| value.cos_type().is_dictionary_based())
}

/// The items of the array under `key`, references are not resolved. Empty for
/// any other type.
pub(super) fn array_items(object: &CosObject, key: &str) -> Vec<CosObject> {
    object
        .key(key)
        .and_then(|value| Some(value.direct_base().as_array()?.items().to_vec()))
        .unwrap_or_default()
}
