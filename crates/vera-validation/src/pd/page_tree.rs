// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/PDPageTree.java,
// pd/PDPageTreeBranch.java, pd/PDPageTreeNode.java

use std::collections::BTreeMap;
use std::sync::Arc;

use vera_parser::cos::{CosArray, CosKey, CosObject, ObjectSpacing};
use vera_parser::limits::{Budget, Memory};
use vera_parser::{Error, Result};

use super::page::PdPage;

/// Estimated bytes of a node and its page.
const NODE_BYTES: usize = 600;

#[derive(Debug)]
pub struct PdPageTree {
    /// The root comes first.
    nodes: Vec<Node>,
    changes: Arc<ParentChanges>,
    memory: Memory,
}

#[derive(Debug)]
struct Node {
    object: CosObject,
    parent: Option<usize>,
    /// Index among the children of the parent.
    position: usize,
    depth: usize,
    /// `getInheritableResources()`
    resources: Option<CosObject>,
    kind: NodeKind,
}

#[derive(Debug)]
enum NodeKind {
    Page(Option<Arc<PdPage>>),
    Branch(Branch),
}

/// `PDPageTreeBranch`
#[derive(Debug)]
struct Branch {
    children: Vec<usize>,
    /// The entry `Count` as it is.
    leaf_count: i32,
    /// No child has the type `Pages`.
    is_terminal: bool,
}

/// A branch whose children are being read.
struct OpenBranch {
    node: usize,
    kids: CosObject,
    len: usize,
    next: usize,
}

impl PdPageTree {
    pub fn new(object: CosObject, budget: &Arc<Budget>) -> Result<Self> {
        let mut builder = Builder {
            nodes: Vec::new(),
            finished: Vec::new(),
            memory: Memory::new(budget),
        };
        builder.build(object)?;
        let changes = Arc::new(builder.parent_changes()?);
        for index in 0..builder.nodes.len() {
            let page = builder.page(index, &changes);
            if let Some(node) = builder.nodes.get_mut(index)
                && let NodeKind::Page(slot) = &mut node.kind
            {
                *slot = page;
            }
        }
        Ok(PdPageTree {
            nodes: builder.nodes,
            changes,
            memory: builder.memory,
        })
    }

    pub(super) fn changed_objects(&self) -> &BTreeMap<CosKey, CosObject> {
        &self.changes.objects
    }

    /// `getPageCount()`: `Count` of the root, whatever the tree contains.
    pub fn page_count(&self) -> i32 {
        self.nodes.first().map_or(0, Node::leaf_count)
    }

    /// All pages up to `Count`. An error if there are fewer, the rest is
    /// ignored if there are more.
    pub fn pages(&self) -> Result<Vec<Arc<PdPage>>> {
        let mut pages = Vec::new();
        let budget = self.memory.budget();
        for index in 0..self.page_count() {
            budget.steps(1)?;
            let page = self
                .find_page(index)?
                .ok_or_else(|| Error::runtime("Invalid page tree"))?;
            pages.push(page);
        }
        Ok(pages)
    }

    /// `findTerminalPDPage(int)`: trusts `Count` of each branch. `None` where
    /// Java throws an exception.
    fn find_page(&self, mut index: i32) -> Result<Option<Arc<PdPage>>> {
        let Some(mut node) = self.nodes.first() else {
            return Ok(None);
        };
        loop {
            let branch = match &node.kind {
                NodeKind::Branch(branch) => branch,
                NodeKind::Page(_) => {
                    let Some(parent) = node.parent.and_then(|parent| self.nodes.get(parent)) else {
                        return Ok(None);
                    };
                    let index = index.wrapping_add(node.position as i32);
                    return Ok(self.child_page(parent, index));
                }
            };
            if branch.is_terminal {
                return Ok(self.child_page(node, index.min(branch.leaf_count)));
            }
            let mut children = branch.children.iter().filter_map(|&i| self.nodes.get(i));
            node = loop {
                self.memory.budget().steps(1)?;
                let Some(child) = children.next() else {
                    break match branch.children.last().and_then(|&i| self.nodes.get(i)) {
                        Some(last) => last,
                        None => return Ok(None),
                    };
                };
                if index < child.leaf_count() {
                    break child;
                }
                index = index.wrapping_sub(child.leaf_count());
            };
        }
    }

    fn child_page(&self, node: &Node, index: i32) -> Option<Arc<PdPage>> {
        let NodeKind::Branch(branch) = &node.kind else {
            return None;
        };
        let child = branch.children.get(usize::try_from(index).ok()?)?;
        match &self.nodes.get(*child)?.kind {
            NodeKind::Page(page) => page.clone(),
            NodeKind::Branch(_) => None,
        }
    }
}

impl Node {
    fn leaf_count(&self) -> i32 {
        match &self.kind {
            NodeKind::Page(_) => 1,
            NodeKind::Branch(branch) => branch.leaf_count,
        }
    }
}

struct Builder {
    nodes: Vec<Node>,
    /// Nodes in the order in which Java sets their `Parent`.
    finished: Vec<usize>,
    memory: Memory,
}

impl Builder {
    fn build(&mut self, root: CosObject) -> Result<()> {
        let mut open: Vec<OpenBranch> = Vec::new();
        open.extend(self.add_branch(root, None)?);
        while let Some(branch) = open.last_mut() {
            if branch.next == branch.len {
                self.close_branch(branch.node);
                open.pop();
                continue;
            }
            let position = branch.next;
            branch.next += 1;
            let parent = branch.node;
            // `Kids` can be a dictionary, whose size is known in Java as well
            let kid = branch
                .kids
                .at(position)
                .ok_or_else(|| Error::runtime("Kids of a page tree node is not an array"))?;
            if self.is_ancestor_key(parent, kid.object_key()) {
                return Err(Error::runtime("Page tree loop found"));
            }
            let kid_type = kid.name_key("Type");
            if kid_type.as_ref().is_some_and(|name| *name == "Page") {
                let node = self.add_node(kid, Some((parent, position)), NodeKind::Page(None))?;
                self.finished.push(node);
            } else if kid_type.is_some_and(|name| name == "Pages") {
                open.extend(self.add_branch(kid, Some((parent, position)))?);
            } else {
                return Err(Error::runtime("unknown type of page tree node"));
            }
        }
        Ok(())
    }

    fn add_branch(
        &mut self,
        object: CosObject,
        parent: Option<(usize, usize)>,
    ) -> Result<Option<OpenBranch>> {
        let kids = object.key("Kids").filter(|kids| !kids.is_empty());
        let node = self.add_node(
            object,
            parent,
            NodeKind::Branch(Branch {
                children: Vec::new(),
                leaf_count: 0,
                is_terminal: true,
            }),
        )?;
        let Some(kids) = kids else {
            self.close_branch(node);
            return Ok(None);
        };
        let kids = kids.direct_base();
        let len = kids
            .size()
            .ok_or_else(|| Error::runtime("Kids of a page tree node has no size"))?;
        Ok(Some(OpenBranch {
            node,
            kids,
            len,
            next: 0,
        }))
    }

    fn close_branch(&mut self, index: usize) {
        if let Some(node) = self.nodes.get_mut(index) {
            let count = node.object.integer_key("Count");
            if let (Some(count), NodeKind::Branch(branch)) = (count, &mut node.kind) {
                branch.leaf_count = count as i32;
            }
        }
        self.finished.push(index);
    }

    fn add_node(
        &mut self,
        object: CosObject,
        parent: Option<(usize, usize)>,
        kind: NodeKind,
    ) -> Result<usize> {
        let index = self.nodes.len();
        self.memory.add(NODE_BYTES)?;
        let mut resources = object.key("Resources").filter(|value| !value.is_empty());
        let mut depth = 0;
        if let Some((parent, _)) = parent
            && let Some(parent) = self.nodes.get_mut(parent)
        {
            depth = parent.depth + 1;
            if depth > self.memory.budget().limits().max_tree_depth {
                return Err(Error::Limit("page tree depth"));
            }
            resources = resources.or_else(|| parent.resources.clone());
            if let NodeKind::Branch(branch) = &mut parent.kind {
                branch.children.push(index);
                branch.is_terminal &= matches!(kind, NodeKind::Page(_));
            }
        }
        self.nodes.push(Node {
            object,
            parent: parent.map(|(parent, _)| parent),
            position: parent.map_or(0, |(_, position)| position),
            depth,
            resources,
            kind,
        });
        Ok(index)
    }

    /// Also true for a direct object below another direct object, both have no
    /// key.
    fn is_ancestor_key(&self, start: usize, key: Option<CosKey>) -> bool {
        let mut current = self.nodes.get(start);
        while let Some(node) = current {
            if node.object.object_key() == key {
                return true;
            }
            current = node.parent.and_then(|parent| self.nodes.get(parent));
        }
        false
    }

    fn page(&self, index: usize, changes: &Arc<ParentChanges>) -> Option<Arc<PdPage>> {
        let node = self.nodes.get(index)?;
        matches!(node.kind, NodeKind::Page(_)).then(|| {
            Arc::new(PdPage::new(
                self.object_with_parent(node),
                node.resources.clone(),
                changes.clone(),
            ))
        })
    }

    fn parent_changes(&self) -> Result<ParentChanges> {
        let budget = self.memory.budget();
        let mut changes = ParentChanges::default();
        for &index in &self.finished {
            let Some(node) = self.nodes.get(index) else {
                continue;
            };
            let Some(parent) = node.parent.and_then(|parent| self.nodes.get(parent)) else {
                continue;
            };
            if node.object.is_indirect() {
                changes.set_parent(&node.object, self.object_with_parent(parent));
            } else {
                let object = self.object_with_parent(node);
                changes.replace_kid(&parent.object, node.position, object, budget)?;
            }
        }
        Ok(changes)
    }

    /// A reference as it is, a direct object with its `Parent`. All ancestors
    /// of a direct node are indirect.
    fn object_with_parent(&self, node: &Node) -> CosObject {
        let mut object = node.object.clone();
        if !object.is_indirect()
            && let Some(parent) = node.parent.and_then(|parent| self.nodes.get(parent))
        {
            object.set_key("Parent", parent.object.clone());
        }
        object
    }
}

/// Indirect objects of the page tree after Java has set `Parent`.
#[derive(Debug, Default)]
pub(super) struct ParentChanges {
    objects: BTreeMap<CosKey, CosObject>,
}

impl ParentChanges {
    /// `getDirectBase()` with the changes applied.
    pub(super) fn direct_base(&self, object: &CosObject) -> CosObject {
        if !object.is_indirect() {
            return object.clone();
        }
        let direct = object.direct_base();
        let key = direct.object_key().or(object.object_key());
        key.and_then(|key| self.objects.get(&key).cloned())
            .unwrap_or(direct)
    }

    fn store(&mut self, reference: &CosObject, object: CosObject) {
        if let Some(key) = object.object_key().or(reference.object_key()) {
            self.objects.insert(key, object);
        }
    }

    fn set_parent(&mut self, node: &CosObject, parent: CosObject) {
        let mut object = self.direct_base(node);
        let known = object.key("Parent").and_then(|old| old.reference_key());
        if known.is_none() || known != parent.reference_key() {
            object.set_key("Parent", parent);
            self.store(node, object);
        }
    }

    /// Replaces a direct item of `Kids`.
    fn replace_kid(
        &mut self,
        parent: &CosObject,
        position: usize,
        kid: CosObject,
        budget: &Budget,
    ) -> Result<()> {
        let mut parent_object = self.direct_base(parent);
        let Some(kids) = parent_object.key("Kids") else {
            return Ok(());
        };
        let old = self.direct_base(&kids);
        let Some(array) = old.as_array() else {
            return Ok(());
        };
        // the array is copied for each kid
        budget.steps(1 + array.len() as u64 / 6)?;
        let mut items = array.items().to_vec();
        if let Some(item) = items.get_mut(position) {
            *item = kid;
        }
        let new = CosObject::from(CosArray::new(items));
        if kids.is_indirect() {
            let mut new = new.with_spacing(ObjectSpacing {
                header: old.is_header_of_object_comply_pdfa(),
                header_format: old.is_header_format_comply_pdfa(),
                end: old.is_end_of_object_comply_pdfa(),
            });
            if let Some(key) = old.object_key() {
                new.set_object_key(key);
            }
            self.store(&kids, new);
        } else {
            parent_object.set_key("Kids", new);
            self.store(parent, parent_object);
        }
        Ok(())
    }
}
