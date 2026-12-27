// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/function/PDType4Function.java

use std::sync::Arc;

use vera_parser::Result;
use vera_parser::cos::{CosObject, FilterFlags};
use vera_parser::parser::{FunctionToken, parse_function};
use vera_parser::source::ByteSource;

pub(super) fn parse(function: &CosObject) -> Result<Vec<CosObject>> {
    let function = function.direct_base();
    let Some(budget) = function
        .as_stream()
        .map(|stream| Arc::clone(stream.budget()))
    else {
        return Ok(Vec::new());
    };
    let mut tokens = Vec::new();
    let result = function
        .data(FilterFlags::Decode)
        .and_then(|data| match data {
            Some(mut data) => {
                let source = ByteSource::from_stream(&mut *data, &budget)?;
                parse_function(source, &mut tokens)
            }
            None => Ok(()),
        });
    match result {
        Err(error) if error.is_io() => return Ok(Vec::new()),
        result => result?,
    }
    Ok(tokens
        .into_iter()
        .map(|token| match token {
            FunctionToken::Operator(name) => name.into(),
            FunctionToken::Number(number) => number,
        })
        .collect())
}
