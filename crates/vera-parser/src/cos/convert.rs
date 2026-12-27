// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/tools/TypeConverter.java

use super::CosObject;
use crate::java::{gregorian_millis, parse_digit};

/// `parseDate`: milliseconds since 1970 for a PDF date `D:YYYYMMDDHHmmSSOHH'mm`.
/// Fields out of range carry over as in `GregorianCalendar`.
pub fn parse_date(text: &str) -> Option<i64> {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    if !units.starts_with(&[u16::from(b'D'), u16::from(b':')]) {
        return None;
    }
    let apostrophe = u16::from(b'\'');
    if units.last() == Some(&apostrophe) {
        units.pop();
        if units.last() == Some(&apostrophe) {
            return None;
        }
    }
    let year = digits(&units, 2, 4)?;
    let field = |offset: usize, default: i32| {
        if units.len() > offset {
            digits(&units, offset, 2)
        } else {
            Some(default)
        }
    };
    let month = field(6, 1)? - 1;
    let day = field(8, 1)?;
    let hour = field(10, 0)?;
    let minute = field(12, 0)?;
    let second = field(14, 0)?;
    let sign = match units.get(16).map(|&unit| u8::try_from(unit)) {
        None => 0,
        Some(Ok(b'Z')) => 0,
        Some(Ok(b'+')) => 1,
        Some(Ok(b'-')) => -1,
        Some(_) => return None,
    };
    let zone_hours = field(17, 0)?;
    if units.get(19).is_some_and(|&unit| unit != apostrophe) {
        return None;
    }
    let zone_minutes = field(20, 0)?;
    if units.len() > 22 || (sign == 0 && (zone_hours != 0 || zone_minutes != 0)) {
        return None;
    }
    // TimeZone.getTimeZone answers an invalid ID with GMT
    let zone_valid = zone_hours <= 23 && zone_minutes <= 59;
    let zone_offset = if zone_valid {
        sign * (zone_hours * 60 + zone_minutes) * 60_000
    } else {
        0
    };
    Some(gregorian_millis(
        year,
        month,
        day,
        hour,
        minute,
        second,
        0,
        zone_offset,
    ))
}

fn digits(units: &[u16], offset: usize, length: usize) -> Option<i32> {
    units
        .get(offset..offset + length)?
        .iter()
        .try_fold(0, |value, &unit| Some(value * 10 + parse_digit(unit)?))
}

/// `getRealArray`: `None` unless every item is a number (or a string, which
/// counts with its length).
pub fn real_array(array: &CosObject) -> Option<Vec<f64>> {
    array
        .resolved()
        .as_array()?
        .items()
        .iter()
        .map(CosObject::real)
        .collect()
}
