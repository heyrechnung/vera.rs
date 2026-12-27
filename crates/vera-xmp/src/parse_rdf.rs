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
// Ported from veraPDF-library v1.30.4: xmp-core/src/main/java/org/verapdf/xmp/impl/ParseRDF.java

use std::collections::HashMap;
use std::sync::Arc;

use crate::consts::{ARRAY_ITEM_NAME, NS_DC, NS_DC_DEPRECATED, NS_RDF, RDF_TYPE, XML_LANG};
use crate::error::{XmpError, XmpErrorCode};
use crate::limits::XmpLimits;
use crate::namespace_registry::NamespaceRegistry;
use crate::utils::normalize_lang_value;
use crate::xml::{Attribute, Document, Element, Name, NodeId, NodeKind};
use crate::xmp_node::{XmpNodeData, XmpNodeId, XmpTree, XmpTreeBuilder};

/// Prefix for elements in a default namespace.
const DEFAULT_PREFIX: &str = "_dflt";

type Result<T> = std::result::Result<T, XmpError>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RdfTerm {
    Other,
    Rdf,
    Id,
    About,
    ParseType,
    Resource,
    NodeId,
    Datatype,
    Description,
    Li,
    AboutEach,
    AboutEachPrefix,
    BagId,
}

impl RdfTerm {
    fn is_property_element_name(self) -> bool {
        matches!(self, RdfTerm::Li | RdfTerm::Other)
    }
}

/// Where a node goes: below the schema node of its namespace, or below another property.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Parent {
    Schema,
    Node(XmpNodeId),
}

fn bad_rdf(message: &'static str) -> XmpError {
    XmpError::new(XmpErrorCode::BadRdf, message)
}

fn bad_xmp(message: &'static str) -> XmpError {
    XmpError::new(XmpErrorCode::BadXmp, message)
}

pub(crate) fn parse(
    document: &Document,
    rdf: NodeId,
    registry: &mut NamespaceRegistry,
    limits: &XmpLimits,
) -> Result<XmpTree> {
    let mut parser = RdfParser {
        document,
        registry,
        builder: XmpTreeBuilder::default(),
        schemas: HashMap::new(),
        name_bytes: 0,
        max_name_bytes: limits.max_name_bytes,
    };
    if let NodeKind::Element(rdf) = document.node(rdf) {
        parser.node_element_list(rdf)?;
    }
    Ok(parser.builder.tree)
}

struct RdfParser<'a> {
    document: &'a Document,
    registry: &'a mut NamespaceRegistry,
    builder: XmpTreeBuilder,
    schemas: HashMap<Arc<str>, XmpNodeId>,
    name_bytes: usize,
    max_name_bytes: usize,
}

impl<'a> RdfParser<'a> {
    fn node(&self, id: XmpNodeId) -> &XmpNodeData {
        self.builder.tree.node(id)
    }

    fn node_mut(&mut self, id: XmpNodeId) -> &mut XmpNodeData {
        self.builder.tree.node_mut(id)
    }

    /// Joins the two parts of a name with their lengths counted against the limit.
    fn join_name(&mut self, prefix: &str, local: Option<&str>) -> Result<String> {
        // Java prints null for the missing local name of ":"
        let name = format!("{prefix}{}", local.unwrap_or("null"));
        self.name_bytes = self.name_bytes.saturating_add(name.len());
        if self.name_bytes > self.max_name_bytes {
            return Err(XmpError::Limit("XMP name length"));
        }
        Ok(name)
    }

    fn node_element_list(&mut self, rdf: &'a Element) -> Result<()> {
        for &child in &rdf.children {
            match self.document.node(child) {
                NodeKind::Text(text) if is_whitespace(text) => {}
                NodeKind::Element(element) => self.node_element(Parent::Schema, element)?,
                _ => return Err(bad_xmp("Top level typed node not allowed")),
            }
        }
        Ok(())
    }

    fn node_element(&mut self, parent: Parent, element: &'a Element) -> Result<()> {
        match rdf_term(&element.name, element.namespace.as_deref()) {
            RdfTerm::Description => {}
            RdfTerm::Other if parent == Parent::Schema => {
                return Err(bad_xmp("Top level typed node not allowed"));
            }
            RdfTerm::Other => {}
            _ => {
                return Err(bad_rdf(
                    "Node element must be rdf:Description or typed node",
                ));
            }
        }
        self.node_element_attrs(parent, element)?;
        self.property_element_list(parent, element)
    }

    fn node_element_attrs(&mut self, parent: Parent, element: &'a Element) -> Result<()> {
        let mut has_exclusive_attr = false;
        for attribute in property_attributes(element) {
            match attribute_term(attribute, element) {
                term @ (RdfTerm::Id | RdfTerm::NodeId | RdfTerm::About) => {
                    if has_exclusive_attr {
                        return Err(bad_rdf("Mutally exclusive about, ID, nodeID attributes"));
                    }
                    has_exclusive_attr = true;
                    if parent == Parent::Schema && term == RdfTerm::About {
                        self.set_about(&attribute.value)?;
                    }
                }
                RdfTerm::Other => {
                    self.add_attribute_node(parent, attribute)?;
                }
                _ => return Err(bad_rdf("Invalid nodeElement attribute")),
            }
        }
        Ok(())
    }

    /// Different values are an error only if both are not empty.
    fn set_about(&mut self, value: &str) -> Result<()> {
        let about = &mut self.builder.tree.about;
        match about {
            Some(about) if !about.is_empty() => {
                if about != value && !value.is_empty() {
                    return Err(bad_xmp("Mismatched top level rdf:about values"));
                }
            }
            _ => *about = Some(value.to_owned()),
        }
        Ok(())
    }

    fn property_element_list(&mut self, parent: Parent, element: &'a Element) -> Result<()> {
        for &child in &element.children {
            match self.document.node(child) {
                NodeKind::Text(text) if is_whitespace(text) => {}
                NodeKind::Element(element) => self.property_element(parent, element)?,
                _ => return Err(bad_rdf("Expected property element node not found")),
            }
        }
        Ok(())
    }

    fn property_element(&mut self, parent: Parent, element: &'a Element) -> Result<()> {
        if !rdf_term(&element.name, element.namespace.as_deref()).is_property_element_name() {
            return Err(bad_rdf("Invalid property element name"));
        }
        // only an empty property element can have more than 3 attributes
        if property_attributes(element).nth(3).is_some() {
            return self.empty_property_element(parent, element);
        }
        // The first attribute other than xml:lang decides. The original wants to skip rdf:ID
        // as well, but its condition does not do that.
        let deciding =
            property_attributes(element).find(|attribute| &*attribute.name.qualified != XML_LANG);
        if let Some(attribute) = deciding {
            return if is_rdf_name(attribute, "datatype") {
                self.literal_property_element(parent, element)
            } else if !is_rdf_name(attribute, "parseType") {
                self.empty_property_element(parent, element)
            } else {
                match attribute.value.as_str() {
                    "Resource" => self.parse_type_resource_property_element(parent, element),
                    "Literal" => Err(bad_xmp("ParseTypeLiteral property element not allowed")),
                    "Collection" => {
                        Err(bad_xmp("ParseTypeCollection property element not allowed"))
                    }
                    _ => Err(bad_xmp("ParseTypeOther property element not allowed")),
                }
            };
        }
        let is_text = |&child: &NodeId| matches!(self.document.node(child), NodeKind::Text(_));
        if element.children.is_empty() {
            self.empty_property_element(parent, element)
        } else if element.children.iter().all(is_text) {
            self.literal_property_element(parent, element)
        } else {
            self.resource_property_element(parent, element)
        }
    }

    fn resource_property_element(&mut self, parent: Parent, element: &'a Element) -> Result<()> {
        if parent == Parent::Schema && &*element.name.qualified == "iX:changes" {
            return Ok(());
        }
        let compound = self.add_element_node(parent, element)?;
        for attribute in property_attributes(element) {
            if &*attribute.name.qualified == XML_LANG {
                self.add_language_qualifier(compound, &attribute.value)?;
            } else if !is_rdf_name(attribute, "ID") {
                return Err(bad_rdf("Invalid attribute for resource property element"));
            }
        }

        let mut found = false;
        for &child in &element.children {
            match self.document.node(child) {
                NodeKind::Text(text) if is_whitespace(text) => {}
                NodeKind::Element(child) if !found => {
                    self.compound_value(compound, child)?;
                    found = true;
                }
                _ if found => {
                    return Err(bad_rdf("Invalid child of resource property element"));
                }
                _ => {
                    return Err(bad_rdf(
                        "Children of resource property element must be XML elements",
                    ));
                }
            }
        }
        if found {
            Ok(())
        } else {
            Err(bad_rdf("Missing child of resource property element"))
        }
    }

    /// Reads the array, the rdf:Description or the typed node that is the value of a property.
    fn compound_value(&mut self, compound: XmpNodeId, element: &'a Element) -> Result<()> {
        let is_rdf = element.namespace.as_deref() == Some(NS_RDF);
        let local = element.name.local();
        let options = &mut self.node_mut(compound).options;
        match local {
            Some("Bag") if is_rdf => options.set_array(true),
            Some("Seq") if is_rdf => {
                options.set_array(true);
                options.set_array_ordered(true);
            }
            Some("Alt") if is_rdf => {
                options.set_array(true);
                options.set_array_ordered(true);
                options.set_array_alternate(true);
            }
            _ => {
                options.set_struct(true);
                if !is_rdf && local != Some("Description") {
                    let Some(namespace) = &element.namespace else {
                        return Err(bad_xmp("All XML elements must be in a namespace"));
                    };
                    let type_name = self.join_name(&format!("{namespace}:"), local)?;
                    self.add_qualifier_node(compound, Arc::from(RDF_TYPE), type_name)?;
                }
            }
        }
        self.node_element(Parent::Node(compound), element)?;
        if self.node(compound).has_value_child {
            self.fixup_qualified_node(compound)?;
        } else {
            self.builder.detect_alt_text(compound);
        }
        Ok(())
    }

    fn literal_property_element(&mut self, parent: Parent, element: &'a Element) -> Result<()> {
        let node = self.add_element_node(parent, element)?;
        for attribute in property_attributes(element) {
            if &*attribute.name.qualified == XML_LANG {
                self.add_language_qualifier(node, &attribute.value)?;
            } else if !is_rdf_name(attribute, "ID") && !is_rdf_name(attribute, "datatype") {
                return Err(bad_rdf("Invalid attribute for literal property element"));
            }
        }
        let mut value = String::new();
        for &child in &element.children {
            match self.document.node(child) {
                NodeKind::Text(text) => value.push_str(text),
                _ => return Err(bad_rdf("Invalid child of literal property element")),
            }
        }
        self.node_mut(node).value = value;
        Ok(())
    }

    fn parse_type_resource_property_element(
        &mut self,
        parent: Parent,
        element: &'a Element,
    ) -> Result<()> {
        let node = self.add_element_node(parent, element)?;
        self.node_mut(node).options.set_struct(true);
        for attribute in property_attributes(element) {
            if &*attribute.name.qualified == XML_LANG {
                self.add_language_qualifier(node, &attribute.value)?;
            } else if !is_rdf_name(attribute, "ID") && !is_rdf_name(attribute, "parseType") {
                return Err(bad_rdf(
                    "Invalid attribute for ParseTypeResource property element",
                ));
            }
        }
        self.property_element_list(Parent::Node(node), element)?;
        if self.node(node).has_value_child {
            self.fixup_qualified_node(node)?;
        }
        Ok(())
    }

    fn empty_property_element(&mut self, parent: Parent, element: &'a Element) -> Result<()> {
        if !element.children.is_empty() {
            return Err(bad_rdf(
                "Nested content not allowed with rdf:resource or property attributes",
            ));
        }
        const RESOURCE_AND_NODE_ID: &str =
            "Empty property element can't have both rdf:resource and rdf:nodeID";
        const VALUE_AND_RESOURCE: &str =
            "Empty property element can't have both rdf:value and rdf:resource";
        const UNRECOGNIZED: &str = "Unrecognized attribute of empty property element";

        let mut has_property_attrs = false;
        let mut has_node_id_attr = false;
        let mut value_attr: Option<&Attribute> = None;
        let mut resource_attr: Option<&Attribute> = None;
        for attribute in property_attributes(element) {
            match attribute_term(attribute, element) {
                RdfTerm::Id => {}
                RdfTerm::Resource => {
                    if has_node_id_attr {
                        return Err(bad_rdf(RESOURCE_AND_NODE_ID));
                    }
                    if value_attr.is_some() {
                        return Err(bad_xmp(VALUE_AND_RESOURCE));
                    }
                    resource_attr = Some(attribute);
                }
                RdfTerm::NodeId => {
                    if resource_attr.is_some() {
                        return Err(bad_rdf(RESOURCE_AND_NODE_ID));
                    }
                    has_node_id_attr = true;
                }
                RdfTerm::Other => {
                    if is_rdf_name(attribute, "value") {
                        if resource_attr.is_some() {
                            return Err(bad_xmp(VALUE_AND_RESOURCE));
                        }
                        value_attr = Some(attribute);
                    } else if &*attribute.name.qualified != XML_LANG {
                        has_property_attrs = true;
                    }
                }
                _ => return Err(bad_rdf(UNRECOGNIZED)),
            }
        }

        let node = self.add_element_node(parent, element)?;
        let main_attr = value_attr.or(resource_attr);
        let is_struct = main_attr.is_none() && has_property_attrs;
        let data = self.node_mut(node);
        if let Some(attribute) = main_attr {
            data.value.clone_from(&attribute.value);
            data.options.set_uri(value_attr.is_none());
        } else if is_struct {
            data.options.set_struct(true);
        }

        for attribute in property_attributes(element) {
            if main_attr.is_some_and(|main_attr| std::ptr::eq(main_attr, attribute)) {
                continue;
            }
            match attribute_term(attribute, element) {
                RdfTerm::Id | RdfTerm::NodeId => {}
                RdfTerm::Other => {
                    if &*attribute.name.qualified == XML_LANG {
                        self.add_language_qualifier(node, &attribute.value)?;
                    } else if is_struct {
                        self.add_attribute_node(Parent::Node(node), attribute)?;
                    } else {
                        let name = attribute.name.qualified.clone();
                        self.add_qualifier_node(node, name, attribute.value.clone())?;
                    }
                }
                _ => return Err(bad_rdf(UNRECOGNIZED)),
            }
        }
        Ok(())
    }

    fn add_element_node(&mut self, parent: Parent, element: &Element) -> Result<XmpNodeId> {
        self.add_child_node(
            parent,
            &element.name,
            element.namespace.as_ref(),
            String::new(),
        )
    }

    fn add_attribute_node(&mut self, parent: Parent, attribute: &Attribute) -> Result<XmpNodeId> {
        let value = attribute.value.clone();
        self.add_child_node(parent, &attribute.name, attribute.namespace.as_ref(), value)
    }

    fn add_child_node(
        &mut self,
        parent: Parent,
        name: &Name,
        namespace: Option<&Arc<str>>,
        value: String,
    ) -> Result<XmpNodeId> {
        let namespace = match namespace {
            None => {
                return Err(bad_rdf(
                    "XML namespace required for all elements and attributes",
                ));
            }
            Some(namespace) if &**namespace == NS_DC_DEPRECATED => Arc::from(NS_DC),
            Some(namespace) => namespace.clone(),
        };
        let original_prefix = name.prefix();
        let prefix = self
            .registry
            .register_namespace(&namespace, original_prefix.unwrap_or(DEFAULT_PREFIX))?;
        let child_name: Arc<str> = Arc::from(self.join_name(&prefix, name.local())?);

        let (parent, is_top_level) = match parent {
            Parent::Schema => (self.schema_node(&namespace), true),
            Parent::Node(parent) => (parent, false),
        };
        let is_array_item = &*child_name == "rdf:li";
        let is_value_node = &*child_name == "rdf:value";
        let parent_options = self.node(parent).options;
        if is_array_item && !parent_options.is_array() {
            return Err(bad_rdf("Misplaced rdf:li element"));
        }
        let (name, namespace_uri) = if is_array_item {
            (Arc::from(ARRAY_ITEM_NAME), None)
        } else {
            (child_name, Some(namespace))
        };
        let child = self.builder.tree.add_node(XmpNodeData {
            name,
            namespace_uri,
            value,
            original_prefix: original_prefix.map(Arc::from),
            ..XmpNodeData::default()
        });
        self.builder.add_child(parent, child, is_value_node)?;
        if is_value_node {
            if is_top_level || !parent_options.is_struct() {
                return Err(bad_rdf("Misplaced rdf:value element"));
            }
            self.node_mut(parent).has_value_child = true;
        }
        Ok(child)
    }

    fn schema_node(&mut self, namespace: &Arc<str>) -> XmpNodeId {
        if let Some(&schema) = self.schemas.get(namespace) {
            return schema;
        }
        let tree = &mut self.builder.tree;
        let schema = tree.add_node(XmpNodeData {
            name: namespace.clone(),
            ..XmpNodeData::default()
        });
        tree.schemas.push(schema);
        self.schemas.insert(namespace.clone(), schema);
        schema
    }

    fn add_language_qualifier(&mut self, parent: XmpNodeId, value: &str) -> Result<()> {
        self.add_qualifier_node(parent, Arc::from(XML_LANG), normalize_lang_value(value))
    }

    fn add_qualifier_node(
        &mut self,
        parent: XmpNodeId,
        name: Arc<str>,
        value: String,
    ) -> Result<()> {
        let data = XmpNodeData {
            name,
            value,
            ..XmpNodeData::default()
        };
        let qualifier = self.builder.tree.add_node(data);
        self.builder.add_qualifier(parent, qualifier)
    }

    /// Replaces a struct with an rdf:value field by that value. The other fields become
    /// qualifiers.
    fn fixup_qualified_node(&mut self, parent: XmpNodeId) -> Result<()> {
        let fields = self.node(parent).children.clone();
        let Some((&value_node, fields)) = fields.split_first() else {
            return Ok(());
        };
        if self.node(value_node).options.has_language() {
            if self.node(parent).options.has_language() {
                return Err(bad_xmp("Redundant xml:lang for rdf:value element"));
            }
            if let Some(language) = self.builder.take_language_qualifier(value_node) {
                self.builder.add_qualifier(parent, language)?;
            }
        }
        self.builder.remove_children(parent);
        let value_node = std::mem::take(self.node_mut(value_node));
        for qualifier in value_node.qualifiers {
            self.builder.add_qualifier(parent, qualifier)?;
        }
        for &field in fields {
            self.builder.add_qualifier(parent, field)?;
        }

        let data = self.node_mut(parent);
        data.has_value_child = false;
        data.options.set_struct(false);
        data.options.merge_with(value_node.options)?;
        data.value = value_node.value;

        for child in value_node.children {
            self.builder.add_child(parent, child, false)?;
        }
        Ok(())
    }
}

/// All attributes except namespace declarations.
fn property_attributes(element: &Element) -> impl Iterator<Item = &Attribute> {
    element
        .attributes
        .iter()
        .filter(|attribute| !attribute.name.is_namespace_declaration())
}

fn is_rdf_name(attribute: &Attribute, local: &str) -> bool {
    attribute.namespace.as_deref() == Some(NS_RDF) && attribute.name.local() == Some(local)
}

/// `Character.isWhitespace` for all characters
fn is_whitespace(text: &str) -> bool {
    text.chars().all(|c| {
        matches!(c, '\t'..='\r' | '\u{1C}'..='\u{1F}')
            || c.is_whitespace() && !matches!(c, '\u{85}' | '\u{A0}' | '\u{2007}' | '\u{202F}')
    })
}

/// The attributes about and ID of an rdf element may lack the prefix.
fn attribute_term(attribute: &Attribute, owner: &Element) -> RdfTerm {
    let namespace = match &attribute.namespace {
        None if matches!(attribute.name.local(), Some("about" | "ID"))
            && owner.namespace.as_deref() == Some(NS_RDF) =>
        {
            Some(NS_RDF)
        }
        namespace => namespace.as_deref(),
    };
    rdf_term(&attribute.name, namespace)
}

fn rdf_term(name: &Name, namespace: Option<&str>) -> RdfTerm {
    if namespace != Some(NS_RDF) {
        return RdfTerm::Other;
    }
    match name.local().unwrap_or_default() {
        "li" => RdfTerm::Li,
        "parseType" => RdfTerm::ParseType,
        "Description" => RdfTerm::Description,
        "about" => RdfTerm::About,
        "resource" => RdfTerm::Resource,
        "RDF" => RdfTerm::Rdf,
        "ID" => RdfTerm::Id,
        "nodeID" => RdfTerm::NodeId,
        "datatype" => RdfTerm::Datatype,
        "aboutEach" => RdfTerm::AboutEach,
        "aboutEachPrefix" => RdfTerm::AboutEachPrefix,
        "bagID" => RdfTerm::BagId,
        _ => RdfTerm::Other,
    }
}
