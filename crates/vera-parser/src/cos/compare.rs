// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: the equals methods of org/verapdf/cos,
// cos/COSBasePair.java

use std::collections::HashSet;
use std::sync::Arc;

use super::{CosObject, CosStream, CosValue};
use crate::limits::Memory;
use crate::{Error, Result};

enum Task {
    /// `first.equals(second, checkedObjects)`
    Compare(CosObject, CosObject),
    /// The same for the targets of two array items.
    CompareDirect(CosObject, CosObject),
    /// What `COSStream.equals` checks after its entries.
    CompareStreamData(Arc<CosStream>, Arc<CosStream>),
    LeaveReference,
}

/// `COSBasePair` list. Java starts a new one behind every reference.
/// Estimated bytes of one pair.
const PAIR_BYTES: usize = 200;

#[derive(Default)]
struct CheckedPairs {
    addresses: HashSet<(usize, usize)>,
    /// Keeps the addresses from being reused.
    objects: Vec<(CosObject, CosObject)>,
}

/// `COSObject.equals`. Fails where Java throws a `NullPointerException` or
/// recurses until the stack overflows.
pub(super) fn deep_equals(first: &CosObject, second: &CosObject) -> Result<bool> {
    if first.is_empty() || second.is_empty() {
        return Ok(first.is_empty() && second.is_empty());
    }
    let mut contexts = vec![CheckedPairs::default()];
    let mut tasks = vec![Task::Compare(first.clone(), second.clone())];
    // only references can repeat a part of an object
    let mut memory: Option<Memory> = None;
    while let Some(task) = tasks.pop() {
        if let Some(memory) = &memory {
            memory.budget().steps(1)?;
        }
        let (first, second) = match task {
            Task::Compare(first, second) => (first, second),
            Task::CompareDirect(first, second) => {
                if let CosValue::Indirect(reference) = &first.value {
                    memory = memory.or_else(|| reference.memory());
                }
                (first.direct_base(), second.direct_base())
            }
            Task::CompareStreamData(first, second) => {
                if stream_data_equals(&first, &second) {
                    continue;
                }
                return Ok(false);
            }
            Task::LeaveReference => {
                contexts.pop();
                continue;
            }
        };
        if first.is_empty() {
            return Err(Error::runtime(
                "NullPointerException: comparison with a missing object",
            ));
        }
        if first.same_object(&second) {
            continue;
        }
        let equal =
            match (&first.value, &second.value) {
                (CosValue::Null, CosValue::Null) => true,
                (CosValue::Boolean(first), CosValue::Boolean(second)) => first == second,
                (CosValue::Integer(first), CosValue::Integer(second)) => first == second,
                // Double.compare: 0.0 differs from -0.0, NaN equals NaN
                (CosValue::Real(first), CosValue::Real(second)) => {
                    first.to_bits() == second.to_bits() || (first.is_nan() && second.is_nan())
                }
                (CosValue::String(first), CosValue::String(second)) => first == second,
                (CosValue::Name(first), CosValue::Name(second)) => first == second,
                (CosValue::Indirect(first), CosValue::Indirect(second)) => {
                    memory = memory.or_else(|| first.memory());
                    let (first, second) = (first.direct(), second.direct());
                    if first.is_empty() || second.is_empty() {
                        first.is_empty() && second.is_empty()
                    } else {
                        if let Some(memory) = &memory
                            && contexts.len() > memory.budget().limits().max_reference_depth
                        {
                            return Err(Error::Limit("reference depth of a comparison"));
                        }
                        contexts.push(CheckedPairs::default());
                        tasks.push(Task::LeaveReference);
                        tasks.push(Task::Compare(first, second));
                        true
                    }
                }
                (CosValue::Array(first_array), CosValue::Array(second_array)) => {
                    if already_checked(contexts.last_mut(), &first, &second, &memory)? {
                        true
                    } else if first_array.len() != second_array.len() {
                        false
                    } else {
                        let pairs = first_array.items().iter().zip(second_array.items());
                        tasks.extend(pairs.rev().map(|(first, second)| {
                            Task::CompareDirect(first.clone(), second.clone())
                        }));
                        true
                    }
                }
                (CosValue::Dictionary(first_dict), CosValue::Dictionary(second_dict)) => {
                    if already_checked(contexts.last_mut(), &first, &second, &memory)? {
                        true
                    } else if first_dict.len() != second_dict.len()
                        || !first_dict.key_set().all(|key| second_dict.known_key(key))
                    {
                        false
                    } else {
                        let start = tasks.len();
                        tasks.extend(first_dict.iter().map(|(key, value)| {
                            Task::Compare(value.clone(), second_dict.key(key))
                        }));
                        tasks[start..].reverse();
                        true
                    }
                }
                (CosValue::Stream(first_stream), CosValue::Stream(second_stream)) => {
                    if !already_checked(contexts.last_mut(), &first, &second, &memory)? {
                        tasks.push(Task::CompareStreamData(
                            Arc::clone(first_stream),
                            Arc::clone(second_stream),
                        ));
                        let start = tasks.len();
                        let entries = first_stream.dictionary.iter();
                        tasks.extend(entries.filter(|(key, _)| !is_ignored(key.as_bytes())).map(
                            |(key, value)| {
                                Task::Compare(value.clone(), second_stream.dictionary.key(key))
                            },
                        ));
                        tasks[start..].reverse();
                    }
                    true
                }
                _ => false,
            };
        if !equal {
            return Ok(false);
        }
    }
    Ok(true)
}

fn already_checked(
    checked: Option<&mut CheckedPairs>,
    first: &CosObject,
    second: &CosObject,
    memory: &Option<Memory>,
) -> Result<bool> {
    let (Some(checked), Some(a), Some(b)) = (checked, first.address(), second.address()) else {
        return Ok(false);
    };
    if !checked.addresses.insert((a.min(b), a.max(b))) {
        return Ok(true);
    }
    if let Some(memory) = memory {
        memory.add(PAIR_BYTES)?;
    }
    checked.objects.push((first.clone(), second.clone()));
    Ok(false)
}

fn is_ignored(key: &[u8]) -> bool {
    matches!(key, b"Filter" | b"DecodeParms" | b"Length")
}

fn stream_data_equals(first: &CosStream, second: &CosStream) -> bool {
    // the shared keys were compared before
    second
        .dictionary
        .key_set()
        .all(|key| is_ignored(key.as_bytes()) || first.dictionary.known_key(key))
        && first.has_same_bytes(second)
        && first.flags == second.flags
}
