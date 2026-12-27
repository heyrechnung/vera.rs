// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/function/*.java

mod operators;

use std::sync::Arc;

use vera_parser::cos::CosObject;
use vera_parser::limits::Memory;
use vera_parser::{Error, Result};

/// Estimated bytes of a function.
const FUNCTION_BYTES: usize = 200;

/// `PDFunction`. Only the structure is ported, no PDF/A rule needs a result.
#[derive(Debug, Clone)]
pub struct PdFunction {
    object: CosObject,
    kind: PdFunctionKind,
}

#[derive(Debug, Clone)]
pub enum PdFunctionKind {
    /// `FunctionType` is missing or unknown.
    Unknown,
    Type0,
    Type2,
    Type3 {
        functions: Arc<[PdFunction]>,
    },
    Type4,
}

impl PdFunction {
    /// `createFunction`: `None` unless `object` is a dictionary or stream.
    pub fn create(object: Option<&CosObject>) -> Result<Option<Self>> {
        match object {
            Some(object) => Self::create_nested(object, 0, &mut None),
            None => Ok(None),
        }
    }

    fn create_nested(
        object: &CosObject,
        depth: usize,
        memory: &mut Option<Memory>,
    ) -> Result<Option<Self>> {
        if !object.cos_type().is_dictionary_based() {
            return Ok(None);
        }
        if memory.is_none() {
            *memory = object.memory();
        }
        if let Some(memory) = memory {
            // Java overflows its stack if a function contains itself
            if depth >= memory.budget().limits().max_depth {
                return Err(Error::Limit("nesting of functions"));
            }
            memory.add(FUNCTION_BYTES)?;
        }
        let kind = match object.integer_key("FunctionType").map(|kind| kind as i32) {
            Some(0) => PdFunctionKind::Type0,
            Some(2) => PdFunctionKind::Type2,
            Some(3) => {
                let functions = object.key("Functions").unwrap_or_default().direct_base();
                let items = functions.as_array().map_or(&[][..], |array| array.items());
                PdFunctionKind::Type3 {
                    functions: items
                        .iter()
                        .filter_map(|item| Self::create_nested(item, depth + 1, memory).transpose())
                        .collect::<Result<_>>()?,
                }
            }
            Some(4) => PdFunctionKind::Type4,
            _ => PdFunctionKind::Unknown,
        };
        Ok(Some(PdFunction {
            object: object.clone(),
            kind,
        }))
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn kind(&self) -> &PdFunctionKind {
        &self.kind
    }

    /// `getOperators()` of a type 4 function: names, integers and reals. Empty
    /// if the program cannot be read.
    pub fn operators(&self) -> Result<Vec<CosObject>> {
        match self.kind {
            PdFunctionKind::Type4 => operators::parse(&self.object),
            _ => Ok(Vec::new()),
        }
    }
}
