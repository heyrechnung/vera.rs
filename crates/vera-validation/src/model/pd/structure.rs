// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/pd/{GFPDStructTreeRoot, GFPDStructTreeNode,
// GFPDStructElem}.java, impl/pd/gfse

use std::rc::Rc;

use vera_parser::cos::{CosObject, Name};

use super::super::common::{object_id, optional_link, unknown_link};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value, cos};
use super::{lang_link, object_property, string_entry};
use crate::PdfSpecification;
use crate::pd::structure::{PdStructElem, PdStructTreeRoot, RoleMapHelper, StructureType};

const ROOT: &str = "PDStructTreeRoot";
const NON_STANDARD: &str = "SENonStandard";
const NUMBERED_HEADING: &str = "SEHn";

/// Standard types and the object types for them. `H1` and so on have a common
/// one.
const ELEMENT_TYPES: &[(&str, &str)] = &[
    ("Annot", "SEAnnot"),
    ("Art", "SEArt"),
    ("Artifact", "SEArtifact"),
    ("Aside", "SEAside"),
    ("BibEntry", "SEBibEntry"),
    ("BlockQuote", "SEBlockQuote"),
    ("Caption", "SECaption"),
    ("Code", "SECode"),
    ("Div", "SEDiv"),
    ("Document", "SEDocument"),
    ("DocumentFragment", "SEDocumentFragment"),
    ("Em", "SEEm"),
    ("FENote", "SEFENote"),
    ("Figure", "SEFigure"),
    ("Form", "SEForm"),
    ("Formula", "SEFormula"),
    ("H", "SEH"),
    ("Index", "SEIndex"),
    ("L", "SEL"),
    ("LBody", "SELBody"),
    ("LI", "SELI"),
    ("Lbl", "SELbl"),
    ("Link", "SELink"),
    ("NonStruct", "SENonStruct"),
    ("Note", "SENote"),
    ("P", "SEP"),
    ("Part", "SEPart"),
    ("Private", "SEPrivate"),
    ("Quote", "SEQuote"),
    ("RB", "SERB"),
    ("RP", "SERP"),
    ("RT", "SERT"),
    ("Reference", "SEReference"),
    ("Ruby", "SERuby"),
    ("Sect", "SESect"),
    ("Span", "SESpan"),
    ("Strong", "SEStrong"),
    ("Sub", "SESub"),
    ("TBody", "SETBody"),
    ("TD", "SETD"),
    ("TFoot", "SETFoot"),
    ("TH", "SETH"),
    ("THead", "SETHead"),
    ("TOC", "SETOC"),
    ("TOCI", "SETOCI"),
    ("TR", "SETR"),
    ("Table", "SETable"),
    ("Title", "SETitle"),
    ("WP", "SEWP"),
    ("WT", "SEWT"),
    ("Warichu", "SEWarichu"),
];

fn element_type(standard_type: Option<&Name>) -> &'static str {
    let Some(name) = standard_type else {
        return NON_STANDARD;
    };
    let known = ELEMENT_TYPES.iter().find(|(known, _)| *name == **known);
    match (known, name.as_bytes()) {
        (Some((_, object_type)), _) => object_type,
        (None, [b'H', b'1'..=b'9', rest @ ..]) if rest.iter().all(u8::is_ascii_digit) => {
            NUMBERED_HEADING
        }
        _ => NON_STANDARD,
    }
}

pub(super) fn structure_root_object(root: CosObject) -> Object {
    Rc::new(StructureRoot(PdStructTreeRoot::new(root)))
}

struct StructureRoot(PdStructTreeRoot);

impl ModelObject<ValidationContext> for StructureRoot {
    fn object_type(&self) -> &'static str {
        ROOT
    }

    fn id(&self) -> Option<String> {
        object_id(self.0.object(), ROOT)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        object_property(ROOT, self.0.object(), name)
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "roleMapNames" => {
                let role_map = self.0.role_map();
                let names = role_map.iter().flat_map(|(key, value)| [key, value]);
                Ok(names.map(|name| Some(cos::unicode_name(name))).collect())
            }
            "K" => elements_link(self.0.struct_children(), context),
            _ => unknown_link(ROOT, name),
        }
    }
}

fn elements_link(elements: Vec<PdStructElem>, context: &ValidationContext) -> Links {
    elements
        .into_iter()
        .map(|element| {
            let standard_type = context.role_map.standard_structure_type(
                element.structure_type()?.as_ref(),
                context.flavour,
                context.document.budget(),
            )?;
            Ok(Some(Rc::new(StructureElement {
                object_type: element_type(standard_type.as_ref().map(StructureType::name)),
                element,
                standard_type,
            }) as Object))
        })
        .collect()
}

struct StructureElement {
    element: PdStructElem,
    object_type: &'static str,
    /// `getStructureElementStandardStructureType`
    standard_type: Option<StructureType>,
}

fn is_same_type(left: &StructureType, right: &StructureType) -> bool {
    left.name() == right.name() && left.namespace_uri() == right.namespace_uri()
}

impl StructureElement {
    /// A type that is mapped to another one although it is a standard type.
    fn remapped_standard_type(&self, context: &ValidationContext) -> ModelResult<Option<String>> {
        let own_type = self.element.structure_type()?;
        if let Some(own_type) = &own_type
            && RoleMapHelper::is_standard_structure_type(own_type, context.flavour)
        {
            let standard_type = self.standard_type.as_ref();
            let is_unchanged = standard_type.is_some_and(|other| is_same_type(own_type, other));
            return Ok((!is_unchanged).then(|| own_type.name().value()));
        }
        let Some(standard_type) = &self.standard_type else {
            return Ok(None);
        };
        let mapped = context.role_map.standard_structure_type(
            Some(standard_type),
            context.flavour,
            context.document.budget(),
        )?;
        let is_unchanged = mapped.is_some_and(|other| is_same_type(standard_type, &other));
        Ok((!is_unchanged).then(|| standard_type.name().value()))
    }

    fn circular_mapping_exists(&self, context: &ValidationContext) -> ModelResult<Option<bool>> {
        let Some(own_type) = self.element.structure_type()? else {
            return Ok(None);
        };
        let is_pdf_2_0 =
            context.flavour.specification().pdf_specification() == PdfSpecification::Iso32000_2_0;
        let budget = context.document.budget();
        Ok(Some(
            context
                .role_map
                .circular_mapping_exist(own_type.name(), budget)?
                || is_pdf_2_0
                    && RoleMapHelper::circular_namespace_mapping_exist(&own_type, budget)?,
        ))
    }
}

impl ModelObject<ValidationContext> for StructureElement {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn id(&self) -> Option<String> {
        let id = object_id(self.element.object(), self.object_type);
        match self.element.object().name_key("S") {
            Some(name) => {
                let id = id.as_deref().unwrap_or("0 0 obj");
                Some(format!("{id} {}", name.unicode_value()))
            }
            None => id,
        }
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "valueS" => {
                let name = self.element.cos_structure_type();
                Ok(name.and_then(|name| name.string()).into())
            }
            "remappedStandardType" => Ok(self.remapped_standard_type(context)?.into()),
            "circularMappingExist" => Ok(self.circular_mapping_exists(context)?.into()),
            "isNotMappedToStandardType" => {
                let is_circular = self.circular_mapping_exists(context)? == Some(true);
                let is_remapped = self.remapped_standard_type(context)?.is_some();
                Ok((!is_remapped && !is_circular).into())
            }
            _ => object_property(self.object_type, self.element.object(), name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "S" => {
                let name = self.element.cos_structure_type();
                optional_link(name.and_then(|name| name.as_name().map(cos::unicode_name)))
            }
            "Lang" => lang_link(self.element.lang()),
            "actualText" => {
                let text = string_entry(self.element.object(), "ActualText");
                optional_link(text.and_then(|text| text.as_string().map(cos::actual_text)))
            }
            "alt" => {
                let text = string_entry(self.element.object(), "Alt");
                optional_link(text.and_then(|text| text.as_string().map(cos::alt)))
            }
            "K" => elements_link(self.element.struct_children(), context),
            _ => unknown_link(self.object_type, name),
        }
    }
}
