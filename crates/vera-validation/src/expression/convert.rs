// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from Rhino 1.7.15.1: org/mozilla/javascript/ScriptRuntime.java, as
// used by veraPDF-library v1.30.4
//! JavaScript conversions and comparisons on property values.

use std::cmp::Ordering;

use super::syntax::Comparison;
use crate::model::Value;

/// `ScriptRuntime.toNumber`
pub fn to_number(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Boolean(value) => f64::from(u8::from(*value)),
        Value::Integer(value) => *value as f64,
        Value::Real(value) => *value,
        Value::String(text) => text_to_number(text),
    }
}

pub fn to_int32(number: f64) -> i32 {
    if !number.is_finite() {
        return 0;
    }
    const RANGE: f64 = 4_294_967_296.0;
    // in 0..2^32, so the cast is exact
    number.trunc().rem_euclid(RANGE) as u32 as i32
}

fn text_to_number(text: &str) -> f64 {
    let text = text.trim_matches(is_white_space);
    if text.is_empty() {
        return 0.0;
    }
    let (negative, unsigned) = match text.as_bytes()[0] {
        b'-' => (true, &text[1..]),
        b'+' => (false, &text[1..]),
        _ => (false, text),
    };
    let sign = if negative { -1.0 } else { 1.0 };
    let hex = unsigned
        .strip_prefix("0x")
        .or_else(|| unsigned.strip_prefix("0X"));
    if let Some(digits) = hex.filter(|digits| !digits.is_empty()) {
        return sign * hex_prefix_to_number(digits);
    }
    if unsigned == "Infinity" {
        return sign * f64::INFINITY;
    }
    let is_number_char = |c: char| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-');
    if !text.chars().all(is_number_char) {
        return f64::NAN;
    }
    text.parse().unwrap_or(f64::NAN)
}

/// Rhino ignores what follows the digits of a hexadecimal number.
fn hex_prefix_to_number(digits: &str) -> f64 {
    let end = digits
        .find(|c: char| !c.is_ascii_hexdigit())
        .unwrap_or(digits.len());
    let digits = digits[..end].trim_start_matches('0');
    if end == 0 {
        return f64::NAN;
    }
    // 25 digits hold every bit that decides the rounding, except for the last
    // one, which stands for all digits that follow.
    let (head, tail) = digits.split_at(digits.len().min(25));
    let head = u128::from_str_radix(head, 16).unwrap_or(0);
    let sticky = u128::from(tail.bytes().any(|digit| digit != b'0'));
    let exponent = i32::try_from(tail.len()).unwrap_or(i32::MAX).min(1024);
    (head | sticky) as f64 * 16f64.powi(exponent)
}

/// `ScriptRuntime.isStrWhiteSpaceChar`
fn is_white_space(c: char) -> bool {
    matches!(
        c,
        '\t'..='\r'
            | ' '
            | '\u{A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

pub fn compare(comparison: Comparison, left: &Value, right: &Value) -> bool {
    match comparison {
        Comparison::Equal => equal(left, right),
        Comparison::NotEqual => !equal(left, right),
        _ => ordering(left, right).is_some_and(|ordering| match comparison {
            Comparison::Less => ordering.is_lt(),
            Comparison::LessOrEqual => ordering.is_le(),
            Comparison::Greater => ordering.is_gt(),
            _ => ordering.is_ge(),
        }),
    }
}

/// `ScriptRuntime.eq`: null equals only null, everything else but two strings
/// is compared as numbers.
fn equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Null, _) | (_, Value::Null) => left == right,
        (Value::String(left), Value::String(right)) => left == right,
        _ => to_number(left) == to_number(right),
    }
}

/// `ScriptRuntime.compare`: null counts as 0.
fn ordering(left: &Value, right: &Value) -> Option<Ordering> {
    match (left, right) {
        (Value::String(left), Value::String(right)) => {
            Some(left.encode_utf16().cmp(right.encode_utf16()))
        }
        _ => to_number(left).partial_cmp(&to_number(right)),
    }
}

/// Java's `toString()` of a value.
pub fn to_text(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Boolean(value) => value.to_string(),
        Value::Integer(value) => value.to_string(),
        Value::Real(value) => double_to_text(*value),
        Value::String(text) => text.to_string(),
    }
}

/// `Double.toString`: the shortest decimal, the closest one if there are
/// several, the one with an even last digit if two are equally close.
///
/// JDK 11 prints more digits than needed for some numbers above 2^53 and below
/// 1e-7. [`argument_text`](super::argument_text) prints those as integers.
fn double_to_text(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value.is_infinite() {
        return format!("{sign}Infinity");
    }
    if value == 0.0 {
        return format!("{sign}0.0");
    }
    let mut scientific = format!("{:e}", value.abs());
    if !scientific.contains('.') {
        // Java looks for the closest decimal with two digits here
        scientific = format!("{:.1e}", value.abs());
    }
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    // `{:e}` rounds up between two decimals, a given precision rounds to even
    let decimals = mantissa.len().saturating_sub(2);
    let even = format!("{:.decimals$e}", value.abs());
    let is_same = even.parse() == Ok(value.abs());
    let mantissa = match even.split_once('e') {
        Some((even, _)) if is_same => even,
        _ => mantissa,
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-3..7).contains(&exponent) {
        return format!("{sign}{mantissa}E{exponent}");
    }
    let digits = mantissa.replace('.', "");
    let digits = digits.trim_end_matches('0');
    let point = 1 + exponent;
    let Ok(point) = usize::try_from(point) else {
        let zeros = "0".repeat(point.unsigned_abs() as usize);
        return format!("{sign}0.{zeros}{digits}");
    };
    if point == 0 {
        return format!("{sign}0.{digits}");
    }
    let (integer, fraction) = digits.split_at_checked(point).unwrap_or((digits, ""));
    let fraction = if fraction.is_empty() { "0" } else { fraction };
    format!("{sign}{integer:0<point$}.{fraction}")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values were printed by Double.toString of JDK 11.
    #[test]
    #[allow(clippy::excessive_precision)]
    fn prints_doubles_like_java() {
        for (value, expected) in [
            (1.0, "1.0"),
            (-0.0, "-0.0"),
            (0.001, "0.001"),
            (0.0009, "9.0E-4"),
            (1.0e-5, "1.0E-5"),
            (1234567.891, "1234567.891"),
            (9999999.0, "9999999.0"),
            (1.0e7, "1.0E7"),
            (1.2345678e7, "1.2345678E7"),
            (5e-324, "4.9E-324"),
            (2e-323, "2.0E-323"),
            (2.0e23, "2.0E23"),
            (f64::MAX, "1.7976931348623157E308"),
            (f64::from(0.1f32), "0.10000000149011612"),
            (0.5, "0.5"),
            (0.0123, "0.0123"),
            (1200000.0, "1200000.0"),
            // between two decimals with 16 digits
            (71.643707275390625, "71.64370727539062"),
            (101.400421142578125, "101.40042114257812"),
            (f64::NEG_INFINITY, "-Infinity"),
            (f64::NAN, "NaN"),
        ] {
            assert_eq!(double_to_text(value), expected);
        }
    }

    // Expected values were computed by ScriptRuntime.toNumber of Rhino 1.7.15.1.
    #[test]
    fn converts_strings_to_numbers_like_rhino() {
        for (text, expected) in [
            ("", 0.0),
            (" \u{A0}\n", 0.0),
            (" 1 ", 1.0),
            ("1e3", 1000.0),
            ("+5", 5.0),
            (".5", 0.5),
            ("5.", 5.0),
            ("0x10", 16.0),
            ("-0x10zz", -16.0),
            ("0x20000000000001", 9007199254740992.0),
            ("0x20000000000003", 9007199254740996.0),
            ("0x100000000000008000000000000001", 8.307674973655726e34),
            ("Infinity", f64::INFINITY),
            ("-Infinity", f64::NEG_INFINITY),
        ] {
            assert_eq!(text_to_number(text), expected, "{text:?}");
        }
        for text in [
            "0x", "0xg", "1 2", "1d", "NaN", "--1", ".", "e5", "1_0", "infinity",
        ] {
            assert!(text_to_number(text).is_nan(), "{text:?}");
        }
    }

    #[test]
    fn converts_to_int32() {
        for (number, expected) in [
            (0.0, 0),
            (-1.9, -1),
            (2147483648.0, -2147483648),
            (4294967297.0, 1),
            (-4294967297.0, -1),
            (9223372036854775807.0, 0),
            (f64::NAN, 0),
            (f64::INFINITY, 0),
        ] {
            assert_eq!(to_int32(number), expected, "{number}");
        }
    }
}
