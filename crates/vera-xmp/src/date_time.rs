// =================================================================================================
// ADOBE SYSTEMS INCORPORATED
// Copyright 2006 Adobe Systems Incorporated
// All Rights Reserved
//
// NOTICE:  Adobe permits you to use, modify, and distribute this file in accordance with the terms
// of the Adobe license agreement accompanying it.
// =================================================================================================
//
// The license agreement is in the file LICENSE-ADOBE of this crate.
// Ported from veraPDF-library v1.30.4:
// xmp-core/src/main/java/org/verapdf/xmp/impl/ISO8601Converter.java,
// xmp-core/src/main/java/org/verapdf/xmp/impl/XMPDateTimeImpl.java

use crate::error::{XmpError, XmpErrorCode};

/// A date as `XMPDateTimeFactory.createFromISO8601` reads it. Missing fields are zero.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct XmpDateTime {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub hour: i32,
    pub minute: i32,
    pub second: i32,
    pub nano_second: i32,
    /// Offset from UTC in milliseconds. None if the text names no time zone.
    pub time_zone_offset: Option<i32>,
}

impl XmpDateTime {
    /// Parses an ISO 8601 date. The empty text is valid, and fields above their maximum are
    /// reduced to it.
    pub fn parse(text: &str) -> Result<XmpDateTime, XmpError> {
        let mut date = XmpDateTime::default();
        if text.is_empty() {
            return Ok(date);
        }
        let mut input = ParseState {
            bytes: text.as_bytes(),
            position: 0,
        };
        // the sign has no effect, the setter of the original takes the absolute value
        if input.peek() == Some(b'-') {
            input.position += 1;
        }

        date.year = input.gather_int("Invalid year in date string", 9999)?;
        match input.next() {
            None => return Ok(date),
            Some(b'-') => {}
            _ => return Err(bad_value("Invalid date string, after year")),
        }
        date.month = input.gather_int("Invalid month in date string", 12)?.max(1);
        match input.next() {
            None => return Ok(date),
            Some(b'-') => {}
            _ => return Err(bad_value("Invalid date string, after month")),
        }
        date.day = input.gather_int("Invalid day in date string", 31)?.max(1);
        match input.next() {
            None => return Ok(date),
            Some(b'T') => {}
            _ => return Err(bad_value("Invalid date string, after day")),
        }

        date.hour = input.gather_int("Invalid hour in date string", 23)?;
        if input.peek() == Some(b':') {
            input.position += 1;
            date.minute = input.gather_int("Invalid minute in date string", 59)?;
            if !matches!(input.peek(), None | Some(b':' | b'Z' | b'+' | b'-')) {
                return Err(bad_value("Invalid date string, after minute"));
            }
        }
        if input.peek() == Some(b':') {
            input.position += 1;
            date.second = input.gather_int("Invalid whole seconds in date string", 59)?;
            if !matches!(input.peek(), None | Some(b'.' | b'Z' | b'+' | b'-')) {
                return Err(bad_value("Invalid date string, after whole seconds"));
            }
            if input.peek() == Some(b'.') {
                input.position += 1;
                date.nano_second = input.gather_nano_seconds()?;
            }
        }

        let sign = match input.next() {
            None => return Ok(date),
            Some(b'Z') => 0,
            Some(b'+') => 1,
            Some(b'-') => -1,
            _ => return Err(bad_value("Invalid date string, after time")),
        };
        let (mut hours, mut minutes) = (0, 0);
        if sign != 0 {
            hours = input.gather_int("Invalid time zone hour in date string", 23)?;
            match input.next() {
                None => {}
                Some(b':') => {
                    minutes = input.gather_int("Invalid time zone minute in date string", 59)?;
                }
                _ => return Err(bad_value("Invalid date string, after time zone hour")),
            }
        }
        date.time_zone_offset = Some((hours * 3600 + minutes * 60) * 1000 * sign);
        if input.peek().is_some() {
            return Err(bad_value("Invalid date string, extra chars at end"));
        }
        Ok(date)
    }

    /// Milliseconds since 1970 of the calendar the original derives from this date. Months and
    /// days of zero count backwards, so 2020 is November 30, 2019. The original applies the
    /// time zone of the JVM to dates without one, here the caller passes its offset from UTC.
    pub fn to_epoch_millis(&self, default_offset_millis: i32) -> i64 {
        let (year, month) = match self.month {
            0 => (i64::from(self.year) - 1, 12),
            month => (i64::from(self.year), i64::from(month)),
        };
        let days = days_before_month(year, month) + i64::from(self.day) - 1;
        let seconds =
            i64::from(self.hour) * 3600 + i64::from(self.minute) * 60 + i64::from(self.second);
        let offset = self.time_zone_offset.unwrap_or(default_offset_millis);
        days * 86_400_000 + seconds * 1000 + i64::from(self.nano_second / 1_000_000)
            - i64::from(offset)
    }
}

/// Days from 1970-01-01 to the first day of a month in the proleptic Gregorian calendar.
fn days_before_month(year: i64, month: i64) -> i64 {
    // years start in March, so that the leap day is the last day of a year
    let year = if month <= 2 { year - 1 } else { year };
    let month = (month + 9) % 12;
    year * 365 + year.div_euclid(4) - year.div_euclid(100)
        + year.div_euclid(400)
        + (month * 153 + 2) / 5
        - 719_468
}

fn bad_value(message: &'static str) -> XmpError {
    XmpError::new(XmpErrorCode::BadValue, message)
}

struct ParseState<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl ParseState<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.position).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.position += 1;
        Some(byte)
    }

    /// Reads digits. The original lets the value overflow before it applies the limits.
    fn gather_int(&mut self, message: &'static str, max: i32) -> Result<i32, XmpError> {
        let start = self.position;
        let mut value: i32 = 0;
        while let Some(digit) = self.peek().filter(u8::is_ascii_digit) {
            value = value.wrapping_mul(10).wrapping_add(i32::from(digit - b'0'));
            self.position += 1;
        }
        if self.position == start {
            Err(bad_value(message))
        } else {
            Ok(value.min(max).max(0))
        }
    }

    fn gather_nano_seconds(&mut self) -> Result<i32, XmpError> {
        let start = self.position;
        let mut value =
            self.gather_int("Invalid fractional seconds in date string", 999_999_999)?;
        if !matches!(self.peek(), None | Some(b'Z' | b'+' | b'-')) {
            return Err(bad_value("Invalid date string, after fractional second"));
        }
        let digits = self.position - start;
        for _ in 9..digits.min(20) {
            value /= 10;
        }
        for _ in digits..9 {
            value *= 10;
        }
        Ok(value)
    }
}
