// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>

const MILLIS_PER_SECOND: i64 = 1_000;
const MILLIS_PER_DAY: i64 = 86_400_000;
/// Days from 0001-01-01 to 1970-01-01, both Gregorian, counted from 1.
const EPOCH_DAY: i64 = 719_163;
/// 1582-10-15, the first Gregorian day of `GregorianCalendar`.
const CUTOVER_DAY: i64 = 577_736;
const CUTOVER_YEAR: i64 = 1582;

fn is_leap_year(year: i64, gregorian: bool) -> bool {
    year.rem_euclid(4) == 0
        && (!gregorian || year.rem_euclid(100) != 0 || year.rem_euclid(400) == 0)
}

/// Day number of the first day of a month, `month` counts from 0.
fn first_day_of_month(year: i64, month: usize, gregorian: bool) -> i64 {
    const DAYS_BEFORE_MONTH: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let past = year - 1;
    let leap_days = if gregorian {
        past.div_euclid(4) - past.div_euclid(100) + past.div_euclid(400)
    } else {
        past.div_euclid(4) - 2
    };
    let leap_day = i64::from(month > 1 && is_leap_year(year, gregorian));
    past * 365 + leap_days + DAYS_BEFORE_MONTH[month % 12] + leap_day + 1
}

/// `getTimeInMillis()` of a lenient `GregorianCalendar` with these fields.
/// `month` counts from 0. Fields out of range carry over, dates before
/// 1582-10-15 are Julian.
#[allow(clippy::too_many_arguments)]
pub fn gregorian_millis(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: i32,
    millis: i32,
    zone_offset_millis: i32,
) -> i64 {
    let time = ((i64::from(hour) * 60 + i64::from(minute)) * 60 + i64::from(second))
        * MILLIS_PER_SECOND
        + i64::from(millis);
    let year = i64::from(year);
    let carried_year = year + i64::from(month.div_euclid(12));
    let month = month.rem_euclid(12) as usize;
    let days = time.div_euclid(MILLIS_PER_DAY) + i64::from(day) - 1;
    let julian = first_day_of_month(carried_year, month, false) + days;
    let gregorian = first_day_of_month(carried_year, month, true) + days;
    // the calendar follows from the year before months carry over
    let fixed_day = if year < CUTOVER_YEAR || gregorian < CUTOVER_DAY {
        julian
    } else {
        gregorian
    };
    (fixed_day - EPOCH_DAY) * MILLIS_PER_DAY + time.rem_euclid(MILLIS_PER_DAY)
        - i64::from(zone_offset_millis)
}

/// The digit zero of each decimal digit block below U+10000 in JDK 11.
const DIGIT_ZEROS: &[u16] = &[
    0x0030, 0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66, 0x0CE6,
    0x0D66, 0x0DE6, 0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80,
    0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0,
    0xFF10,
];

/// `Character.digit(char, 10)`
pub fn parse_digit(unit: u16) -> Option<i32> {
    let index = DIGIT_ZEROS
        .partition_point(|&zero| zero <= unit)
        .checked_sub(1)?;
    let value = unit - DIGIT_ZEROS[index];
    (value < 10).then_some(i32::from(value))
}
