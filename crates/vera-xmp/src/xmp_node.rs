// =================================================================================================
// ADOBE SYSTEMS INCORPORATED
// Copyright 2006 Adobe Systems Incorporated
// All Rights Reserved
//
// NOTICE:  Adobe permits you to use, modify, and distribute this file in accordance with the terms
// of the Adobe license agreement accompanying it.
// =================================================================================================
//
// The license agreement is in the file LICENSE-ADOBE of this crate.
// Ported from veraPDF-library v1.30.4:
// xmp-core/src/main/java/org/verapdf/xmp/impl/XMPNode.java,
// xmp-core/src/main/java/org/verapdf/xmp/impl/XMPNodeUtils.java

use std::collections::HashSet;
use std::sync::Arc;

use crate::consts::{ARRAY_ITEM_NAME, RDF_TYPE, X_DEFAULT, XML_LANG};
use crate::error::{XmpError, XmpErrorCode};
use crate::property_options::PropertyOptions;

/// Position of a node within its `XmpMeta`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct XmpNodeId(u32);

#[derive(Debug, Default)]
pub(crate) struct XmpNodeData {
    /// The registered prefix and the local name, "[]" for an array item or the namespace of a
    /// schema node. Qualifiers from attributes keep their name in the document.
    pub name: Arc<str>,
    pub namespace_uri: Option<Arc<str>>,
    pub value: String,
    /// The prefix in the document.
    pub original_prefix: Option<Arc<str>>,
    pub children: Vec<XmpNodeId>,
    pub qualifiers: Vec<XmpNodeId>,
    pub options: PropertyOptions,
    pub has_value_child: bool,
}

impl XmpNodeData {
    pub(crate) fn is_language_node(&self) -> bool {
        &*self.name == XML_LANG
    }

    fn is_type_node(&self) -> bool {
        &*self.name == RDF_TYPE
    }
}

#[derive(Debug, Default)]
pub(crate) struct XmpTree {
    nodes: Vec<XmpNodeData>,
    /// Value of rdf:about. The original keeps it as the name of the root node.
    pub about: Option<String>,
    /// Children of the root node, one per namespace.
    pub schemas: Vec<XmpNodeId>,
}

impl XmpTree {
    pub(crate) fn new() -> Self {
        XmpTree::default()
    }

    pub(crate) fn node(&self, id: XmpNodeId) -> &XmpNodeData {
        &self.nodes[id.0 as usize]
    }

    pub(crate) fn node_mut(&mut self, id: XmpNodeId) -> &mut XmpNodeData {
        &mut self.nodes[id.0 as usize]
    }

    pub(crate) fn get(&self, id: XmpNodeId) -> Option<&XmpNodeData> {
        self.nodes.get(id.0 as usize)
    }

    pub(crate) fn add_node(&mut self, data: XmpNodeData) -> XmpNodeId {
        // the XML node limit keeps the count far below u32::MAX
        let id = XmpNodeId(self.nodes.len() as u32);
        self.nodes.push(data);
        id
    }
}

/// Builds the tree and rejects duplicate names. The original searches all siblings instead of
/// a set.
#[derive(Default)]
pub(crate) struct XmpTreeBuilder {
    pub tree: XmpTree,
    child_names: HashSet<(XmpNodeId, Arc<str>)>,
    qualifier_names: HashSet<(XmpNodeId, Arc<str>)>,
}

impl XmpTreeBuilder {
    /// Adds a child at the end, or in front of all others.
    pub(crate) fn add_child(
        &mut self,
        parent: XmpNodeId,
        child: XmpNodeId,
        first: bool,
    ) -> Result<(), XmpError> {
        let name = self.tree.node(child).name.clone();
        if &*name != ARRAY_ITEM_NAME && !self.child_names.insert((parent, name.clone())) {
            return Err(XmpError::new(
                XmpErrorCode::BadXmp,
                format!("Duplicate property or field node '{name}'"),
            ));
        }
        let children = &mut self.tree.node_mut(parent).children;
        children.insert(if first { 0 } else { children.len() }, child);
        Ok(())
    }

    pub(crate) fn remove_children(&mut self, parent: XmpNodeId) {
        for child in std::mem::take(&mut self.tree.node_mut(parent).children) {
            self.child_names
                .remove(&(parent, self.tree.node(child).name.clone()));
        }
    }

    /// Keeps xml:lang in front of all other qualifiers and rdf:type right after it.
    pub(crate) fn add_qualifier(
        &mut self,
        parent: XmpNodeId,
        qualifier: XmpNodeId,
    ) -> Result<(), XmpError> {
        let node = self.tree.node_mut(qualifier);
        let name = node.name.clone();
        if &*name != ARRAY_ITEM_NAME && !self.qualifier_names.insert((parent, name.clone())) {
            return Err(XmpError::new(
                XmpErrorCode::BadXmp,
                format!("Duplicate '{name}' qualifier"),
            ));
        }
        node.options.set_qualifier(true);
        let (is_language, is_type) = (node.is_language_node(), node.is_type_node());

        let parent = self.tree.node_mut(parent);
        parent.options.set_has_qualifiers(true);
        let index = if is_language {
            parent.options.set_has_language(true);
            0
        } else if is_type {
            parent.options.set_has_type(true);
            usize::from(parent.options.has_language()).min(parent.qualifiers.len())
        } else {
            parent.qualifiers.len()
        };
        parent.qualifiers.insert(index, qualifier);
        Ok(())
    }

    /// Removes the first qualifier, which has to be xml:lang.
    pub(crate) fn take_language_qualifier(&mut self, parent: XmpNodeId) -> Option<XmpNodeId> {
        let node = self.tree.node_mut(parent);
        if !node.options.has_language() || node.qualifiers.is_empty() {
            return None;
        }
        let language = node.qualifiers.remove(0);
        node.options.set_has_language(false);
        if node.qualifiers.is_empty() {
            node.options.set_has_qualifiers(false);
        }
        Some(language)
    }

    /// An rdf:Alt array is an alt-text array as soon as one of its items has a language.
    pub(crate) fn detect_alt_text(&mut self, array: XmpNodeId) {
        let node = self.tree.node(array);
        let has_language = |&child: &XmpNodeId| self.tree.node(child).options.has_language();
        if node.options.is_array_alternate() && node.children.iter().any(has_language) {
            self.tree.node_mut(array).options.set_array_alt_text(true);
            self.normalize_lang_array(array);
        }
    }

    /// Moves the x-default item to the front. If it was the second item, the item that was
    /// first takes over its value.
    fn normalize_lang_array(&mut self, array: XmpNodeId) {
        let children = &self.tree.node(array).children;
        let position = children.iter().skip(1).position(|&child| {
            let first = self.tree.node(child).qualifiers.first();
            first.is_some_and(|&qualifier| self.tree.node(qualifier).value == X_DEFAULT)
        });
        let Some(position) = position.map(|position| position + 1) else {
            return;
        };
        let children = &mut self.tree.node_mut(array).children;
        let default = children.remove(position);
        children.insert(0, default);
        if position == 1
            && let Some(&second) = children.get(1)
        {
            let value = self.tree.node(default).value.clone();
            self.tree.node_mut(second).value = value;
        }
    }
}
