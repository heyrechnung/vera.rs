// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: Type2CharStringParser.java

use vera_parser::limits::Budget;

use super::{CffNumber, CharStringReader, PaddedBytes};
use crate::cff::index::CffIndex;
use crate::input::Parsed;

pub(in crate::cff) struct Subroutines<'a> {
    /// `None` if the font has no such INDEX.
    pub index: Option<&'a CffIndex>,
    pub bias: i32,
}

/// The extra operand of the first operator, `None` if there is no such
/// operand. It is relative to `nominalWidthX`.
pub(in crate::cff) fn char_string_width(
    char_string: PaddedBytes<'_>,
    local_subrs: &Subroutines<'_>,
    global_subrs: &Subroutines<'_>,
    budget: &Budget,
) -> Parsed<Option<CffNumber>> {
    let mut reader = CharStringReader::new(char_string, budget);
    while let Some(operator) = reader.next_byte()? {
        let stack = &reader.stack;
        let has_width = match operator {
            255 => {
                let number = reader.operand_i32()? as f32 / 65536.0;
                reader.push(CffNumber::Real(number))?;
                continue;
            }
            32.. => {
                let number = reader.short_number(operator)?;
                reader.push(number)?;
                continue;
            }
            28 => {
                let number = reader.operand_i16()?;
                reader.push(CffNumber::Integer(number.into()))?;
                continue;
            }
            10 => {
                call_subroutine(&mut reader, local_subrs)?;
                continue;
            }
            29 => {
                call_subroutine(&mut reader, global_subrs)?;
                continue;
            }
            // return
            11 => continue,
            // hstem, vstem, hstemhm, cntrmask, hintmask, vstemhm
            1 | 3 | 18 | 19 | 20 | 23 => stack.len() % 2 == 1,
            // endchar with 4 operands is seac
            14 => !stack.is_empty() && stack.len() != 4,
            // vmoveto, hmoveto
            4 | 22 => stack.len() > 1,
            // rmoveto
            21 => stack.len() > 2,
            _ => false,
        };
        return Ok(stack.first().copied().filter(|_| has_width));
    }
    Ok(None)
}

/// An unknown number is ignored if it is too high and an error if it is
/// negative.
fn call_subroutine<'a>(
    reader: &mut CharStringReader<'a, '_>,
    subroutines: &Subroutines<'a>,
) -> Parsed<()> {
    let Some(operand) = reader.stack.pop() else {
        return Ok(());
    };
    let number = (operand.integer() as i32).wrapping_add(subroutines.bias);
    match subroutines.index {
        Some(index) if index.len() as i64 > i64::from(number.max(0)) => {
            reader.call(index.get(number)?)
        }
        _ => Ok(()),
    }
}
