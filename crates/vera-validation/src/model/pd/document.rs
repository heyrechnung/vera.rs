// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/pd/GFPDDocument.java

use std::rc::Rc;

use vera_parser::cos::{CosObject, CosType};

use super::super::common::{knows_key, link, optional_link, unknown_link, unknown_property};
use super::super::metadata::metadata_object;
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use super::action::{action_object, additional_actions_link};
use super::form::form_object;
use super::optional_content::optional_content_object;
use super::outline::outlines;
use super::output_intent::{output_color_space, output_intents_link};
use super::page::page_object;
use super::structure::structure_root_object;
use super::{destination_object, lang_link, plain_object, string_entry};
use crate::pd::catalog::PdCatalog;
use crate::pd::metadata::PdMetadata;

const DOCUMENT: &str = "PDDocument";
const PERMS: &str = "PDPerms";

pub(in crate::model) fn document_object() -> Object {
    Rc::new(DocumentObject)
}

struct DocumentObject;

fn metadata(catalog: &PdCatalog) -> Option<PdMetadata> {
    catalog
        .metadata()
        .filter(|metadata| PdMetadata::is_metadata_object(metadata.object()))
}

fn contains_alternate_presentations(catalog: &CosObject) -> bool {
    let names = catalog.key("Names").unwrap_or_default();
    let presentations = names.key("AlternatePresentations").unwrap_or_default();
    !presentations.is_empty() && presentations.cos_type() != CosType::Null
}

impl ModelObject<ValidationContext> for DocumentObject {
    fn object_type(&self) -> &'static str {
        DOCUMENT
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        let document = Rc::clone(&context.pd_document);
        let catalog = document.catalog();
        Ok(match name {
            "containsAA" => knows_key(catalog.object(), "AA").into(),
            "containsAlternatePresentations" => {
                contains_alternate_presentations(catalog.object()).into()
            }
            "containsMetadata" => metadata(catalog).is_some().into(),
            "containsStructTreeRoot" => document.struct_tree_root().is_some().into(),
            "containsXRefStream" => context.document.is_contains_xref_stream().into(),
            "outputColorSpace" => return output_color_space(&catalog.output_intents(), context),
            "Version" => catalog.version().into(),
            "entries" => "".into(),
            _ => return unknown_property(DOCUMENT, name),
        })
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        let document = Rc::clone(&context.pd_document);
        let catalog = document.catalog();
        match name {
            "outputIntents" => output_intents_link(catalog.output_intents()),
            "pages" => {
                let pages = document.pages()?.into_iter();
                pages
                    .map(|page| Ok(Some(page_object(page, context)?)))
                    .collect()
            }
            "metadata" => optional_link(metadata(catalog).map(|data| metadata_object(data, true))),
            "AcroForm" => optional_link(catalog.acro_form().map(form_object)),
            "AA" => additional_actions_link(catalog.additional_actions()),
            "OpenAction" => optional_link(catalog.open_action().map(action_object)),
            "OpenActionDestination" => {
                let action = catalog.object().key("OpenAction").unwrap_or_default();
                let is_destination = action.cos_type() == CosType::Array;
                optional_link(is_destination.then(|| destination_object(action)))
            }
            "Outlines" => outlines(catalog, context.document.budget()),
            "OCProperties" => optional_link(catalog.oc_properties().map(optional_content_object)),
            "StructTreeRoot" => match document.struct_tree_root() {
                Some(root) => link(structure_root_object(root.object().clone())),
                None => Ok(Vec::new()),
            },
            "Lang" => lang_link(string_entry(catalog.object(), "Lang")),
            "Perms" => {
                let perms = catalog.object().key("Perms").unwrap_or_default();
                let is_dictionary = perms.cos_type().is_dictionary_based();
                optional_link(is_dictionary.then(|| Rc::new(Perms(perms)) as Object))
            }
            _ => unknown_link(DOCUMENT, name),
        }
    }
}

/// Unlike the other types it has no ID.
struct Perms(CosObject);

impl ModelObject<ValidationContext> for Perms {
    fn object_type(&self) -> &'static str {
        PERMS
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        plain_object(PERMS, self.0.clone()).property(name, context)
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(PERMS, name)
    }
}
