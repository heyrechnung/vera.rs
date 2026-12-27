// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/structure/PDNumberTreeNode.java

use std::collections::HashMap;
use std::sync::OnceLock;

use vera_parser::Result;
use vera_parser::cos::{CosObject, CosType};

use super::document::array_items;
use super::name_tree::AncestorKeys;

/// Kids and numbers are read once.
/// Estimated bytes of a node, which stays in memory.
const NODE_BYTES: usize = 300;

#[derive(Debug)]
pub struct PdNumberTreeNode {
    object: CosObject,
    ancestors: AncestorKeys,
    limits: OnceLock<Option<(i64, i64)>>,
    kids: OnceLock<Result<Vec<PdNumberTreeNode>>>,
    nums: OnceLock<HashMap<i64, CosObject>>,
}

impl PdNumberTreeNode {
    pub fn new(object: CosObject) -> Self {
        // the only key cannot repeat
        let ancestors = AncestorKeys::default()
            .with(&object, "")
            .unwrap_or_default();
        Self::with_ancestors(object, ancestors)
    }

    fn with_ancestors(object: CosObject, ancestors: AncestorKeys) -> Self {
        PdNumberTreeNode {
            object,
            ancestors,
            limits: OnceLock::new(),
            kids: OnceLock::new(),
            nums: OnceLock::new(),
        }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// `getObject(Long)`: the value can be empty or null and still ends the
    /// search. A node with `Nums` hides its `Kids`.
    pub fn get(&self, key: i64) -> Result<Option<CosObject>> {
        let mut memory = None;
        let mut open = vec![self];
        while let Some(node) = open.pop() {
            memory = memory.or_else(|| node.object.memory());
            if let Some(memory) = &memory {
                memory.budget().steps(1)?;
                memory.grow_to(open.len() * NODE_BYTES)?;
            }
            if node
                .limits()
                .is_some_and(|(first, last)| key < first || key > last)
            {
                continue;
            }
            if node.object.known_key("Nums") == Some(true) {
                if let Some(value) = node.nums().get(&key) {
                    return Ok(Some(value.clone()));
                }
            } else {
                open.extend(node.kids()?.iter().rev());
            }
        }
        Ok(None)
    }

    /// Only counts with two integers.
    fn limits(&self) -> Option<(i64, i64)> {
        let read = || {
            let limits = array_items(&self.object, "Limits");
            let integer = |index: usize| {
                limits
                    .get(index)
                    .filter(|value| value.cos_type() == CosType::Integer)?
                    .integer()
            };
            Some((integer(0)?, integer(1)?))
        };
        *self.limits.get_or_init(read)
    }

    /// Every item is a node, whatever its type.
    fn kids(&self) -> Result<&[PdNumberTreeNode]> {
        let read = || {
            array_items(&self.object, "Kids")
                .into_iter()
                .map(|object| {
                    let ancestors = self.ancestors.with(&object, "Loop inside number tree")?;
                    Ok(Self::with_ancestors(object, ancestors))
                })
                .collect()
        };
        match self.kids.get_or_init(read) {
            Ok(kids) => Ok(kids),
            Err(error) => Err(error.clone()),
        }
    }

    /// The last value of a repeated key counts.
    fn nums(&self) -> &HashMap<i64, CosObject> {
        self.nums.get_or_init(|| {
            array_items(&self.object, "Nums")
                .chunks_exact(2)
                .filter_map(|pair| match pair {
                    [key, value] if key.cos_type() == CosType::Integer => {
                        Some((key.integer()?, value.clone()))
                    }
                    _ => None,
                })
                .collect()
        })
    }
}
