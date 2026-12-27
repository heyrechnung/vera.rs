// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/model/impl/axl/AXLPDFAIdentification.java

use std::rc::Rc;

use vera_parser::Error;
use vera_xmp::consts::NS_PDFA_ID;
use vera_xmp::{XmpError, XmpMeta, XmpNode};

use super::{string_or_null, unknown_link, unknown_property};
use crate::model::{ModelObject, ModelRef, ModelResult, Value};

const TYPE: &str = "PDFAIdentification";

pub(super) struct PdfaIdentification {
    metadata: Rc<XmpMeta>,
}

impl PdfaIdentification {
    pub(super) fn new(metadata: Rc<XmpMeta>) -> Self {
        PdfaIdentification { metadata }
    }
}

impl<C> ModelObject<C> for PdfaIdentification {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn property(&self, name: &str, _: &mut C) -> ModelResult<Value> {
        let metadata = &self.metadata;
        let prefix = |name| {
            let property = metadata.property(NS_PDFA_ID, name);
            Ok(string_or_null(property.and_then(XmpNode::prefix)))
        };
        match name {
            "part" => {
                let part = none_if_invalid(metadata.pdfa_identification_part())?;
                Ok(part.map_or(Value::Null, |part| Value::Integer(part.into())))
            }
            "conformance" => {
                none_if_invalid(metadata.pdfa_identification_conformance()).map(string_or_null)
            }
            "rev" => none_if_invalid(metadata.pdfa_revision_year()).map(string_or_null),
            "partPrefix" => prefix("part"),
            "conformancePrefix" => prefix("conformance"),
            "revPrefix" => prefix("rev"),
            "amdPrefix" => prefix("amd"),
            "corrPrefix" => prefix("corr"),
            _ => unknown_property(TYPE, name),
        }
    }

    fn linked_objects(&self, link: &str, _: &mut C) -> ModelResult<Vec<Option<ModelRef<C>>>> {
        unknown_link(TYPE, link)
    }
}

/// A property that is not a valid simple value counts as missing.
fn none_if_invalid<T>(result: Result<Option<T>, XmpError>) -> ModelResult<Option<T>> {
    match result {
        Ok(value) => Ok(value),
        Err(error) if error.is_xmp_exception() => Ok(None),
        Err(_) => Err(Error::Limit("PDF/A identification").into()),
    }
}
