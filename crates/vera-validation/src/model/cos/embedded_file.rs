// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/external/GFEmbeddedFile.java

use std::rc::Rc;

use vera_parser::Error;
use vera_parser::cos::CosObject;

use super::super::common::{object_id, unknown_link, unknown_property};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use crate::Flavour;
use crate::model_parser::embedded_file_complies;

const EMBEDDED_FILE: &str = "EmbeddedFile";
/// Steps for each file, however small it is.
const VALIDATION_STEPS: u64 = 1000;

/// How deep the document lies in other documents.
#[derive(Debug, Clone, Copy, Default)]
pub struct EmbeddingDepth(usize);

fn complies(
    stream: &CosObject,
    flavours: &[Flavour],
    context: &ValidationContext,
) -> ModelResult<bool> {
    let EmbeddingDepth(depth) = context.embedding_depth;
    let budget = context.document.budget();
    if depth >= budget.limits().max_embedded_depth {
        return Err(Error::Limit("nesting of embedded files").into());
    }
    budget.steps(VALIDATION_STEPS)?;
    embedded_file_complies(stream, flavours, EmbeddingDepth(depth + 1))
}

pub(super) fn embedded_file(stream: CosObject) -> Object {
    Rc::new(EmbeddedFile(stream))
}

struct EmbeddedFile(CosObject);

impl ModelObject<ValidationContext> for EmbeddedFile {
    fn object_type(&self) -> &'static str {
        EMBEDDED_FILE
    }

    fn id(&self) -> Option<String> {
        object_id(&self.0, EMBEDDED_FILE)
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        let is_valid = |flavours: &[Flavour]| Ok(complies(&self.0, flavours, context)?.into());
        match name {
            "Subtype" => Ok(self.0.name_key_string_value("Subtype").into()),
            "isValidPDFA12" => is_valid(&[Flavour::Pdfa1B, Flavour::Pdfa2B]),
            "isValidPDFA124" => is_valid(&[Flavour::Pdfa1B, Flavour::Pdfa2B, Flavour::Pdfa4]),
            _ => unknown_property(EMBEDDED_FILE, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(EMBEDDED_FILE, name)
    }
}
