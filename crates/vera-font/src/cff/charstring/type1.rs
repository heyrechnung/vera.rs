// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: Type1CharStringParser.java

use std::collections::HashMap;

use vera_parser::limits::Budget;

use super::{CffNumber, CharStringReader, PaddedBytes};
use crate::input::Parsed;

/// The width set by the first `hsbw` or `sbw`, or by a call of a subroutine
/// that is listed in `subr_widths`. Other subroutines are not executed.
pub(crate) fn char_string_width(
    char_string: PaddedBytes<'_>,
    subr_widths: Option<&HashMap<i32, CffNumber>>,
    budget: &Budget,
) -> Parsed<Option<CffNumber>> {
    let mut reader = CharStringReader::new(char_string, budget);
    while let Some(operator) = reader.next_byte()? {
        match operator {
            255 => {
                let number = CffNumber::Integer(reader.operand_i32()?);
                reader.push(number)?;
            }
            32.. => {
                let number = reader.short_number(operator)?;
                reader.push(number)?;
            }
            0 => reader.skip_padding(),
            // vmoveto, hlineto, vlineto, hmoveto
            4 | 6 | 7 | 22 => reader.pop(1),
            // hstem, vstem, rlineto, rmoveto
            1 | 3 | 5 | 21 => reader.pop(2),
            // vhcurveto, hvcurveto
            30 | 31 => reader.pop(4),
            // rrcurveto
            8 => reader.pop(6),
            // hsbw
            13 => return Ok(reader.stack.pop()),
            // callsubr
            10 => {
                let number = reader.stack.pop();
                if let (Some(number), Some(subr_widths)) = (number, subr_widths)
                    && let Some(width) = subr_widths.get(&(number.integer() as i32))
                {
                    return Ok(Some(*width));
                }
            }
            12 => match reader.operand_byte()? {
                // vstem3, hstem3
                1 | 2 => reader.pop(6),
                // seac
                6 => reader.pop(5),
                // sbw
                7 => {
                    reader.pop(1);
                    return Ok(reader.stack.pop());
                }
                12 => divide(&mut reader)?,
                // pop
                17 => reader.pop(1),
                // setcurrentpoint
                33 => reader.pop(2),
                _ => {}
            },
            _ => {}
        }
    }
    Ok(None)
}

fn divide(reader: &mut CharStringReader<'_, '_>) -> Parsed<()> {
    if let [.., dividend, divisor] = reader.stack[..] {
        reader.pop(2);
        let quotient = f64::from(dividend.real()) / f64::from(divisor.real());
        reader.push(CffNumber::Real(quotient as f32))?;
    }
    Ok(())
}
