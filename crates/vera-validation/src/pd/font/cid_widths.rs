// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/font/CIDWArray.java, CIDWArrayRange.java

use std::collections::HashMap;

use vera_parser::cos::{CosArray, CosType};
use vera_parser::{Error, Result};

/// `W` of a CIDFont.
#[derive(Debug, Default)]
pub struct CidWidths {
    widths: HashMap<i32, f64>,
    ranges: Vec<CidWidthRange>,
}

#[derive(Debug)]
struct CidWidthRange {
    first: i32,
    last: i32,
    width: f64,
}

impl CidWidths {
    /// A range without a width ends the array. A first CID that is not a
    /// number is an exception.
    pub fn new(array: &CosArray) -> Result<Self> {
        let mut result = CidWidths::default();
        let mut index = 0;
        while index < array.len() {
            let first = array
                .at(index)
                .integer()
                .ok_or_else(|| Error::runtime("W array without a first CID"))?
                as i32;
            let next = array.at(index + 1);
            match next.cos_type() {
                CosType::Integer => {
                    let Some(width) = array.at(index + 2).real() else {
                        return Ok(result);
                    };
                    result.ranges.push(CidWidthRange {
                        first,
                        last: next.integer().unwrap_or_default() as i32,
                        width,
                    });
                    index += 3;
                }
                CosType::Array => {
                    result.add_widths(first, next.direct_base().as_array());
                    index += 2;
                }
                _ => index += 2,
            }
        }
        Ok(result)
    }

    fn add_widths(&mut self, first: i32, widths: Option<&CosArray>) {
        let items = widths.map_or(&[][..], |widths| widths.items());
        for (index, width) in items.iter().enumerate() {
            if width.cos_type().is_number()
                && let Some(width) = width.real()
            {
                self.widths.insert(first.wrapping_add(index as i32), width);
            }
        }
    }

    /// Single widths come before ranges, the first range wins.
    pub fn width(&self, cid: i32) -> Option<f64> {
        self.widths.get(&cid).copied().or_else(|| {
            self.ranges
                .iter()
                .find(|range| (range.first..=range.last).contains(&cid))
                .map(|range| range.width)
        })
    }
}
