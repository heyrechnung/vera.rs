// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::sync::Arc;

use super::XmlError;
use crate::error::XmpError;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NodeId(u32);

/// A qualified name. A name that starts with a colon has an empty prefix, not none.
#[derive(Clone, Debug)]
pub(crate) struct Name {
    pub qualified: Arc<str>,
    pub colon: Option<usize>,
}

impl Name {
    pub(crate) fn prefix(&self) -> Option<&str> {
        self.colon.and_then(|colon| self.qualified.get(..colon))
    }

    /// None only for the name ":".
    pub(crate) fn local(&self) -> Option<&str> {
        let start = self.colon.map_or(0, |colon| colon + 1);
        self.qualified
            .get(start..)
            .filter(|local| !local.is_empty())
    }

    /// Whether an attribute of this name declares a namespace.
    pub(crate) fn is_namespace_declaration(&self) -> bool {
        self.prefix()
            .map_or(&*self.qualified == "xmlns", |prefix| prefix == "xmlns")
    }
}

#[derive(Debug)]
pub(crate) struct Attribute {
    pub name: Name,
    pub namespace: Option<Arc<str>>,
    pub value: String,
}

#[derive(Debug)]
pub(crate) struct Element {
    pub name: Name,
    pub namespace: Option<Arc<str>>,
    /// Sorted by qualified name, as in the DOM of the JDK.
    pub attributes: Vec<Attribute>,
    pub children: Vec<NodeId>,
}

#[derive(Debug)]
pub(crate) enum NodeKind {
    Element(Element),
    Text(String),
    CData,
    ProcessingInstruction { target: String, data: String },
}

#[derive(Debug)]
pub(crate) struct Document {
    max_nodes: usize,
    nodes: Vec<NodeKind>,
    /// Attributes count towards the node limit, too.
    attribute_count: usize,
    /// Nodes outside any element: the root element and processing instructions.
    pub children: Vec<NodeId>,
}

impl Document {
    pub(super) fn new(max_nodes: usize) -> Self {
        Document {
            // a node ID has 32 bits
            max_nodes: max_nodes.min(u32::MAX as usize),
            nodes: Vec::new(),
            attribute_count: 0,
            children: Vec::new(),
        }
    }

    pub(crate) fn node(&self, id: NodeId) -> &NodeKind {
        &self.nodes[id.0 as usize]
    }

    pub(super) fn node_mut(&mut self, id: NodeId) -> &mut NodeKind {
        &mut self.nodes[id.0 as usize]
    }

    /// Appends a node to an element, or to the document itself.
    pub(super) fn append(
        &mut self,
        parent: Option<NodeId>,
        kind: NodeKind,
    ) -> Result<NodeId, XmlError> {
        if let NodeKind::Element(element) = &kind {
            self.attribute_count += element.attributes.len();
        }
        if self.nodes.len() + self.attribute_count >= self.max_nodes {
            return Err(XmlError::Refused(XmpError::Limit("XML node count")));
        }
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(kind);
        match parent.map(|parent| self.node_mut(parent)) {
            Some(NodeKind::Element(element)) => element.children.push(id),
            _ => self.children.push(id),
        }
        Ok(id)
    }
}
