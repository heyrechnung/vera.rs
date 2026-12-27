// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDNameTreeNode.java

use std::collections::HashMap;
use std::sync::Arc;

use vera_parser::cos::{CosKey, CosObject};
use vera_parser::{Error, Result};

use super::document::array_items;

/// Keys of the indirect nodes from a tree node up to the root.
/// Estimated bytes of a node or value in a list that grows.
const NODE_BYTES: usize = 200;

#[derive(Debug, Clone, Default)]
pub(super) struct AncestorKeys {
    last: Option<Arc<AncestorKey>>,
    depth: usize,
}

#[derive(Debug)]
struct AncestorKey {
    key: CosKey,
    parent: Option<Arc<AncestorKey>>,
}

impl AncestorKeys {
    /// Adds the key of `object`, `loop_message` is the error if it is known
    /// already.
    pub(super) fn with(&self, object: &CosObject, loop_message: &str) -> Result<Self> {
        let mut last = self.last.clone();
        if let Some(key) = object.object_key() {
            let mut ancestor = self.last.as_deref();
            while let Some(known) = ancestor {
                if known.key == key {
                    return Err(Error::runtime(loop_message));
                }
                ancestor = known.parent.as_deref();
            }
            last = Some(Arc::new(AncestorKey { key, parent: last }));
        }
        if let Some(memory) = object.memory()
            && self.depth >= memory.budget().limits().max_tree_depth
        {
            return Err(Error::Limit("tree depth"));
        }
        Ok(AncestorKeys {
            last,
            depth: self.depth + 1,
        })
    }
}

#[derive(Debug, Clone)]
pub struct PdNameTreeNode {
    object: CosObject,
    ancestors: AncestorKeys,
}

impl PdNameTreeNode {
    /// `create(COSObject)`: a root, which is a dictionary.
    pub fn new(object: CosObject) -> Self {
        // the only key cannot repeat
        let ancestors = AncestorKeys::default()
            .with(&object, "")
            .unwrap_or_default();
        PdNameTreeNode { object, ancestors }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// Other items than dictionaries and streams are skipped. An error if one
    /// of the kids is an ancestor.
    pub fn kids(&self) -> Result<Vec<PdNameTreeNode>> {
        array_items(&self.object, "Kids")
            .into_iter()
            .filter(|item| item.cos_type().is_dictionary_based())
            .map(|object| {
                let ancestors = self.ancestors.with(&object, "Loop in name tree")?;
                Ok(PdNameTreeNode { object, ancestors })
            })
            .collect()
    }

    /// In file order. A repeated key keeps its first place and gets the last
    /// value.
    pub fn names(&self) -> Vec<(String, CosObject)> {
        let items = array_items(&self.object, "Names");
        let mut names: Vec<(String, CosObject)> = Vec::new();
        let mut places = HashMap::new();
        for pair in items.chunks(2) {
            let Some(key) = pair.first().and_then(CosObject::string) else {
                continue;
            };
            let value = pair.get(1).cloned().unwrap_or_default();
            let place = *places.entry(key.clone()).or_insert(names.len());
            match names.get_mut(place) {
                Some((_, old)) => *old = value,
                None => names.push((key, value)),
            }
        }
        names
    }

    /// `getObjects()`: the values of this node, then of its kids. A name that
    /// occurs in several nodes counts each time.
    pub fn objects(&self) -> Result<Vec<CosObject>> {
        let mut objects = Vec::new();
        let mut memory = None;
        let mut open = vec![self.clone()];
        while let Some(node) = open.pop() {
            objects.extend(node.names().into_iter().map(|(_, value)| value));
            let kids = node.kids()?;
            memory = memory.or_else(|| node.object.memory());
            if let Some(memory) = &memory {
                memory.grow_to((objects.len() + open.len() + kids.len()) * NODE_BYTES)?;
            }
            open.extend(kids.into_iter().rev());
        }
        Ok(objects)
    }
}
