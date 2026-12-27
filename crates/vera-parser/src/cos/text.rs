// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: the toString methods of org/verapdf/cos

use super::{CosObject, CosValue};
use crate::{Error, Result};

enum Part {
    Object(CosObject, usize),
    Text(&'static str),
}

/// `COSObject.toString()`, `None` for null.
pub(super) fn to_java_string(object: &CosObject) -> Result<Option<String>> {
    // only references can repeat a part of an object
    let mut memory = object.memory();
    let object = object.direct_base();
    if object.is_empty() {
        return Ok(None);
    }
    let mut text = String::new();
    let mut counted = 0;
    let mut parts = vec![Part::Object(object, 0)];
    while let Some(part) = parts.pop() {
        if let Some(memory) = &memory {
            memory.budget().steps(1)?;
            memory.add(2 * (text.len() - counted))?;
            counted = text.len();
        }
        let (object, depth) = match part {
            Part::Object(object, depth) => {
                memory = memory.or_else(|| object.memory());
                (object.direct_base(), depth)
            }
            Part::Text(part) => {
                text.push_str(part);
                continue;
            }
        };
        match &object.value {
            CosValue::Empty | CosValue::Null | CosValue::Indirect(_) => text.push_str("null"),
            // Java appends an identity hash code
            CosValue::Boolean(_) => text.push_str("org.verapdf.cos.COSBoolean@0"),
            CosValue::Integer(value) => text.push_str(&value.to_string()),
            CosValue::Real(value) => text.push_str(&real_to_string(*value)),
            CosValue::String(value) => text.push_str(&value.to_java_string()),
            CosValue::Name(name) => text.push_str(&name.to_string()),
            CosValue::Array(array) => {
                if let Some(memory) = &memory
                    && depth >= memory.budget().limits().max_reference_depth
                {
                    return Err(Error::Limit("reference depth of a text"));
                }
                text.push('[');
                parts.push(Part::Text("]"));
                for (index, item) in array.items().iter().enumerate().rev() {
                    parts.push(Part::Object(item.clone(), depth + 1));
                    if index > 0 {
                        parts.push(Part::Text(", "));
                    }
                }
            }
            CosValue::Dictionary(dictionary) => {
                text.push_str(&format!("dictionary(size = {})", dictionary.len()));
            }
            CosValue::Stream(stream) => {
                text.push_str(&format!("stream(size = {})", stream.real_stream_size));
            }
        }
    }
    Ok(Some(text))
}

/// `COSReal.toString()`: at most six decimals, at least one. Java prints more
/// digits than necessary for some values from 2^54 on.
fn real_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "\u{221e}" } else { "-\u{221e}" }.into();
    }
    let shortest = value.to_string();
    let Some((_, decimals)) = shortest.split_once('.') else {
        return shortest + ".0";
    };
    // rounds the exact value half to even, which `to_string` does not
    let mut text = format!("{value:.*}", decimals.len().min(6));
    while text.ends_with('0') && !text.ends_with(".0") {
        text.pop();
    }
    text
}
