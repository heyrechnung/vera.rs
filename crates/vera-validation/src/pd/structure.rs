// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/structure,
// tools/TaggedPDFHelper.java, tools/TaggedPDFRoleMapHelper.java,
// tools/TaggedPDFConstants.java

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use vera_parser::cos::{CosKey, CosObject, CosType, Name};
use vera_parser::java::{JavaHash, JavaHashMap};
use vera_parser::limits::Budget;
use vera_parser::{Error, Result};

use super::document::{array_items, dictionary_based_key, typed_key};
use super::number_tree::PdNumberTreeNode;
use crate::{Flavour, PdfSpecification, Specification};

/// Following a role map from one type to the next.
const MAPPING_STEPS: u64 = 5;

const PDF_NAMESPACE: &str = "http://iso.org/pdf/ssn";
const PDF2_NAMESPACE: &str = "http://iso.org/pdf2/ssn";
const MATH_ML_NAMESPACE: &str = "http://www.w3.org/1998/Math/MathML";

const COMMON_TYPES: &[&str] = &[
    "Document",
    "Part",
    "Div",
    "Caption",
    "Sect",
    "NonStruct",
    "H",
    "P",
    "L",
    "LI",
    "Lbl",
    "LBody",
    "Table",
    "TR",
    "TH",
    "TD",
    "Span",
    "Link",
    "Figure",
    "Formula",
    "Form",
];
const TYPES_ONLY_IN_1_4_AND_1_7: &[&str] = &[
    "Art",
    "BlockQuote",
    "TOC",
    "TOCI",
    "Index",
    "Private",
    "Quote",
    "Note",
    "Reference",
    "BibEntry",
    "Code",
    "H1",
    "H2",
    "H3",
    "H4",
    "H5",
    "H6",
];
const TYPES_SINCE_1_7: &[&str] = &[
    "THead", "TBody", "TFoot", "Annot", "Ruby", "Warichu", "RB", "RT", "RP", "WT", "WP",
];
const TYPES_SINCE_2_0: &[&str] = &[
    "DocumentFragment",
    "Aside",
    "Title",
    "FENote",
    "Sub",
    "Em",
    "Strong",
    "Artifact",
];

fn contains(types: &[&str], name: &Name) -> bool {
    types.iter().any(|value| *name == **value)
}

fn is_pdf_1_4_type(name: &Name) -> bool {
    contains(COMMON_TYPES, name) || contains(TYPES_ONLY_IN_1_4_AND_1_7, name)
}

fn is_pdf_1_7_type(name: &Name) -> bool {
    is_pdf_1_4_type(name) || contains(TYPES_SINCE_1_7, name)
}

fn is_pdf_2_0_type(name: &Name) -> bool {
    contains(COMMON_TYPES, name)
        || contains(TYPES_SINCE_1_7, name)
        || contains(TYPES_SINCE_2_0, name)
        || is_numbered_heading(name)
}

/// `H1`, `H2` and so on without an upper bound.
fn is_numbered_heading(name: &Name) -> bool {
    matches!(name.as_bytes(), [b'H', b'1'..=b'9', rest @ ..] if rest.iter().all(u8::is_ascii_digit))
}

#[derive(Debug)]
pub struct PdStructTreeRoot {
    object: CosObject,
    parent_tree: OnceLock<Option<PdNumberTreeNode>>,
}

impl PdStructTreeRoot {
    pub fn new(object: CosObject) -> Self {
        PdStructTreeRoot {
            object,
            parent_tree: OnceLock::new(),
        }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// `getRoleMap()` in the order of Java. Values that are no names are left
    /// out.
    pub fn role_map(&self) -> JavaHashMap<Name, Name> {
        let mut role_map = JavaHashMap::new();
        if let Some(object) = typed_key(&self.object, "RoleMap", CosType::Dictionary) {
            let object = object.direct_base();
            for (key, value) in object.as_dictionary().into_iter().flatten() {
                if let Some(value) = value.name() {
                    role_map.insert(key.clone(), value);
                }
            }
        }
        role_map
    }

    pub fn parent_tree(&self) -> Option<&PdNumberTreeNode> {
        self.parent_tree
            .get_or_init(|| {
                dictionary_based_key(&self.object, "ParentTree").map(PdNumberTreeNode::new)
            })
            .as_ref()
    }

    pub fn struct_children(&self) -> Vec<PdStructElem> {
        struct_children(&self.object)
    }
}

#[derive(Debug, Clone)]
pub struct PdStructElem {
    object: CosObject,
}

impl PdStructElem {
    pub fn new(object: CosObject) -> Self {
        PdStructElem { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// `getCOSStructureType()`: the name under `S`.
    pub fn cos_structure_type(&self) -> Option<CosObject> {
        typed_key(&self.object, "S", CosType::Name).map(|value| value.direct_base())
    }

    /// The string under `Lang`.
    pub fn lang(&self) -> Option<CosObject> {
        typed_key(&self.object, "Lang", CosType::String).map(|value| value.direct_base())
    }

    /// Empty if the entry is missing.
    pub fn actual_text(&self) -> CosObject {
        self.object.key("ActualText").unwrap_or_default()
    }

    /// Fails like [`StructureType::from_objects`].
    pub fn structure_type(&self) -> Result<Option<StructureType>> {
        StructureType::from_objects(
            &self.object.key("S").unwrap_or_default(),
            &self.object.key("NS").unwrap_or_default(),
        )
    }

    pub fn struct_children(&self) -> Vec<PdStructElem> {
        struct_children(&self.object)
    }
}

/// `TaggedPDFHelper.getStructNodeStructChildren`
fn struct_children(parent: &CosObject) -> Vec<PdStructElem> {
    if parent.cos_type() != CosType::Dictionary {
        return Vec::new();
    }
    let children = parent.key("K").unwrap_or_default();
    if is_struct_elem(&children) {
        return vec![PdStructElem::new(children)];
    }
    array_items(parent, "K")
        .into_iter()
        .filter(is_struct_elem)
        .map(PdStructElem::new)
        .collect()
}

fn is_struct_elem(object: &CosObject) -> bool {
    object.cos_type() == CosType::Dictionary
        && object
            .name_key("Type")
            .is_none_or(|name| name == "StructElem")
}

/// A structure type with its namespace.
#[derive(Debug, Clone)]
pub struct StructureType {
    name: Name,
    namespace: Option<PdStructureNamespace>,
}

impl StructureType {
    /// `createStructureType(COSObject, COSObject)`: an error if the namespace
    /// is a direct dictionary.
    pub fn from_objects(name: &CosObject, namespace: &CosObject) -> Result<Option<Self>> {
        let Some(name) = name.name() else {
            return Ok(None);
        };
        let namespace = (namespace.cos_type() == CosType::Dictionary)
            .then(|| PdStructureNamespace::new(namespace.clone()))
            .transpose()?;
        Ok(Some(StructureType { name, namespace }))
    }

    /// `createStructureType(COSObject)`: a name or an array of name and
    /// namespace.
    fn from_mapping(object: &CosObject) -> Result<Option<Self>> {
        let object = object.direct_base();
        if let Some(name) = object.as_name() {
            return Ok(Some(StructureType {
                name: name.clone(),
                namespace: None,
            }));
        }
        match object.as_array().map(|array| array.items()) {
            Some([name, namespace, ..]) => Self::from_objects(name, namespace),
            _ => Ok(None),
        }
    }

    /// `getType()`
    pub fn name(&self) -> &Name {
        &self.name
    }

    /// `getNameSpaceURI()`: the one of PDF 1.7 without a namespace, `None` if
    /// the namespace has no name.
    pub fn namespace_uri(&self) -> Option<String> {
        match &self.namespace {
            None => Some(PDF_NAMESPACE.to_owned()),
            Some(namespace) => namespace.ns(),
        }
    }

    fn visit_key(&self) -> (Name, Option<CosKey>) {
        let namespace = self.namespace.as_ref().map(|namespace| namespace.key);
        (self.name.clone(), namespace)
    }
}

/// `PDStructureNameSpace`
#[derive(Debug, Clone)]
struct PdStructureNamespace {
    object: CosObject,
    key: CosKey,
}

impl PdStructureNamespace {
    fn new(object: CosObject) -> Result<Self> {
        let key = object
            .object_key()
            .ok_or_else(|| Error::runtime("COSObject argument can not be direct"))?;
        Ok(PdStructureNamespace { object, key })
    }

    fn ns(&self) -> Option<String> {
        self.object.string_key("NS")
    }

    fn role_map_ns(&self) -> Option<CosObject> {
        typed_key(&self.object, "RoleMapNS", CosType::Dictionary)
    }
}

/// `TaggedPDFRoleMapHelper` and `TaggedPDFHelper`: maps structure types to
/// standard types. Belongs to one document.
#[derive(Debug, Default)]
pub struct RoleMapHelper {
    role_map: JavaHashMap<Name, Name>,
}

impl RoleMapHelper {
    pub fn new(role_map: JavaHashMap<Name, Name>) -> Self {
        RoleMapHelper { role_map }
    }

    /// `PDStructElem.getStructureTypeStandardStructureType`
    pub fn standard_structure_type(
        &self,
        structure_type: Option<&StructureType>,
        flavour: Flavour,
        budget: &Budget,
    ) -> Result<Option<StructureType>> {
        let Some(structure_type) = structure_type else {
            return Ok(None);
        };
        if is_pdf_2_0(flavour) {
            return self.default_structure_type(structure_type, budget);
        }
        let standard_type = self.standard_type(&structure_type.name, flavour, budget)?;
        Ok(standard_type.map(|name| StructureType {
            name,
            namespace: structure_type.namespace.clone(),
        }))
    }

    /// `PDStructElem.isStandardStructureType`: without a look at the role map.
    pub fn is_standard_structure_type(structure_type: &StructureType, flavour: Flavour) -> bool {
        if is_pdf_2_0(flavour) {
            is_standard_in_namespace(structure_type)
        } else {
            is_standard_type(&structure_type.name, flavour)
        }
    }

    /// `getStandardType` for the parts 1 to 3. Part 1 never maps a standard
    /// type. The others follow the role map first, so a standard type that is
    /// mapped into a loop has no result.
    fn standard_type(
        &self,
        name: &Name,
        flavour: Flavour,
        budget: &Budget,
    ) -> Result<Option<Name>> {
        let is_part_1 = flavour.specification() == Specification::Iso19005_1;
        let mut mapped = self.role_map.get(name);
        let keeps_name = is_part_1 || mapped.is_none_or(|mapped| mapped == name);
        if keeps_name && is_standard_type(name, flavour) {
            return Ok(Some(name.clone()));
        }
        let mut visited = HashSet::from([name]);
        while let Some(current) = mapped {
            budget.steps(MAPPING_STEPS)?;
            if !visited.insert(current) {
                return Ok(None);
            }
            if is_standard_type(current, flavour) {
                return Ok(Some(current.clone()));
            }
            mapped = self.role_map.get(current);
        }
        Ok(None)
    }

    /// `circularMappingExist`
    pub fn circular_mapping_exist(&self, name: &Name, budget: &Budget) -> Result<bool> {
        let mut visited = HashSet::from([name]);
        let mut current = self.role_map.get(name);
        while let Some(name) = current {
            budget.steps(MAPPING_STEPS)?;
            if !visited.insert(name) {
                return Ok(true);
            }
            current = self.role_map.get(name);
        }
        Ok(false)
    }

    /// `TaggedPDFHelper.isCircularMappingExist`: whether the role maps of the
    /// namespaces lead back to a type. Only the last type of each namespace
    /// is compared, another loop ends the search without a result.
    pub fn circular_namespace_mapping_exist(
        start: &StructureType,
        budget: &Budget,
    ) -> Result<bool> {
        let without_role_map = RoleMapHelper::default();
        let mut visited = HashSet::from([start.visit_key()]);
        let mut last_names = HashMap::new();
        let mut previous = start.clone();
        while let Some(current) = without_role_map.equivalent(&previous)? {
            budget.steps(MAPPING_STEPS)?;
            if let Some(uri) = previous.namespace_uri() {
                last_names.insert(uri, previous.name);
            }
            let last_name = current.namespace_uri().and_then(|uri| last_names.get(&uri));
            if last_name == Some(&current.name) {
                return Ok(true);
            }
            if !visited.insert(current.visit_key()) {
                return Ok(false);
            }
            previous = current;
        }
        Ok(false)
    }

    /// `getDefaultStructureType` for part 4.
    fn default_structure_type(
        &self,
        start: &StructureType,
        budget: &Budget,
    ) -> Result<Option<StructureType>> {
        let mut visited = HashSet::from([start.visit_key()]);
        let mut current = self.equivalent(start)?;
        if current
            .as_ref()
            .is_none_or(|current| visited.contains(&current.visit_key()))
        {
            return Ok(is_standard_in_namespace(start).then(|| start.clone()));
        }
        while let Some(structure_type) = current {
            budget.steps(MAPPING_STEPS)?;
            if !visited.insert(structure_type.visit_key()) {
                break;
            }
            if is_standard_in_namespace(&structure_type) {
                return Ok(Some(structure_type));
            }
            current = self.equivalent(&structure_type)?;
        }
        Ok(None)
    }

    /// `getEquivalent`: the role map of the namespace counts before the
    /// general one, which only applies to PDF 1.7.
    fn equivalent(&self, structure_type: &StructureType) -> Result<Option<StructureType>> {
        if let Some(namespace) = &structure_type.namespace {
            if let Some(mapping) = namespace.role_map_ns() {
                let target = mapping.key(&structure_type.name).unwrap_or_default();
                return StructureType::from_mapping(&target);
            }
            if namespace.ns().as_deref() != Some(PDF_NAMESPACE) {
                return Ok(None);
            }
        }
        let mapped = self.role_map.get(&structure_type.name);
        Ok(mapped.map(|name| StructureType {
            name: name.clone(),
            namespace: None,
        }))
    }
}

fn is_pdf_2_0(flavour: Flavour) -> bool {
    flavour.specification().pdf_specification() == PdfSpecification::Iso32000_2_0
}

/// `TaggedPDFRoleMapHelper.isStandardType`
fn is_standard_type(name: &Name, flavour: Flavour) -> bool {
    if flavour.specification() == Specification::Iso19005_1 {
        is_pdf_1_4_type(name)
    } else {
        is_pdf_1_7_type(name)
    }
}

/// `TaggedPDFHelper.isStandardType`: a namespace without a name is PDF 1.7
/// here, unlike in `equivalent`.
fn is_standard_in_namespace(structure_type: &StructureType) -> bool {
    match structure_type.namespace_uri().as_deref() {
        None | Some(PDF_NAMESPACE) => is_pdf_1_7_type(&structure_type.name),
        Some(PDF2_NAMESPACE) => is_pdf_2_0_type(&structure_type.name),
        Some(uri) => uri == MATH_ML_NAMESPACE,
    }
}

/// `StructureElementAccessObject`: how content finds its structure element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StructureElementAccessObject {
    struct_parent: Option<i64>,
    struct_parents: Option<i64>,
}

impl StructureElementAccessObject {
    /// `object` is a page, a form XObject or the like.
    pub fn new(object: &CosObject) -> Self {
        StructureElementAccessObject {
            struct_parent: object.integer_key("StructParent"),
            struct_parents: object.integer_key("StructParents"),
        }
    }

    /// `StructParent` counts before the marked content.
    pub fn structure_element(
        &self,
        parent_tree: &PdNumberTreeNode,
        mcid: Option<i64>,
    ) -> Result<Option<CosObject>> {
        if let Some(struct_parent) = self.struct_parent {
            return parent_tree.get(struct_parent);
        }
        let Some((mcid, struct_parents)) = mcid.zip(self.struct_parents) else {
            return Ok(None);
        };
        let Ok(mcid) = usize::try_from(mcid) else {
            return Ok(None);
        };
        let parents = parent_tree.get(struct_parents)?;
        Ok(
            parents
                .and_then(|parents| parents.direct_base().as_array()?.items().get(mcid).cloned()),
        )
    }

    /// `hashCode()`, part of the ID of a glyph.
    pub fn hash_code(&self) -> i32 {
        let hash = |value: Option<i64>| value.map_or(0, |value| value.java_hash());
        hash(self.struct_parent)
            .wrapping_mul(31)
            .wrapping_add(hash(self.struct_parents))
    }
}
