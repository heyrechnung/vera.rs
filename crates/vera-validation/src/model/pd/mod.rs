// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/pd/{GFPDObject, GFPDDestination,
// GFPDEncryption, actions/GFPDMediaClip, signature/GFPDPerms}.java
//! The types of the PD layer without those of the page content.

mod action;
mod annotation;
mod document;
mod form;
mod optional_content;
mod outline;
mod output_intent;
mod page;
mod signature;
mod structure;

use std::rc::Rc;

use vera_parser::cos::{CosObject, CosType};

use super::common::{entries, object_id, optional_link, unknown_link, unknown_property};
use super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value, cos};
pub(super) use document::document_object;

pub(super) fn encryption_object(object: CosObject) -> Object {
    plain_object("PDEncryption", object)
}

fn destination_object(object: CosObject) -> Object {
    plain_object("PDDestination", object)
}

/// A type without rules on own properties.
fn plain_object(object_type: &'static str, object: CosObject) -> Object {
    Rc::new(PlainObject {
        object_type,
        object,
    })
}

struct PlainObject {
    object_type: &'static str,
    object: CosObject,
}

impl ModelObject<ValidationContext> for PlainObject {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn id(&self) -> Option<String> {
        object_id(&self.object, self.object_type)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        object_property(self.object_type, &self.object, name)
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(self.object_type, name)
    }
}

/// The properties of `PDObject`.
fn object_property(object_type: &str, object: &CosObject, name: &str) -> ModelResult<Value> {
    match name {
        "entries" => entries(object),
        _ => unknown_property(object_type, name),
    }
}

fn string_entry(object: &CosObject, key: &str) -> Option<CosObject> {
    let value = object.key(key)?.direct_base();
    (value.cos_type() == CosType::String).then_some(value)
}

fn lang_link(lang: Option<CosObject>) -> Links {
    optional_link(lang.and_then(|lang| lang.as_string().map(cos::lang)))
}

/// The entry `Dest` if there is no entry `A`.
fn destination_link(object: &CosObject) -> Links {
    let destination = object.key("Dest").unwrap_or_default();
    let is_used = !destination.is_empty() && !super::common::knows_key(object, "A");
    optional_link(is_used.then(|| destination_object(destination)))
}

/// The structure element an annotation or a form field belongs to.
fn structure_parent(
    struct_parent: Option<i64>,
    context: &ValidationContext,
) -> ModelResult<Option<CosObject>> {
    let tree = context
        .pd_document
        .struct_tree_root()
        .and_then(|root| root.parent_tree());
    Ok(match struct_parent.zip(tree) {
        Some((key, tree)) => tree.get(key)?,
        None => None,
    })
}

fn structure_parent_lang(struct_parent: Option<i64>, context: &ValidationContext) -> Links {
    let parent = structure_parent(struct_parent, context)?;
    lang_link(parent.and_then(|parent| string_entry(&parent, "Lang")))
}
