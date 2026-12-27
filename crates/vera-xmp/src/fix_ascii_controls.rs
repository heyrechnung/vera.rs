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
// xmp-core/src/main/java/org/verapdf/xmp/impl/FixASCIIControlsReader.java

use crate::utils::is_control_char;

/// Replaces control characters and references to control characters with spaces.
pub(crate) fn fix_ascii_controls(text: &str) -> String {
    let mut fixed = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '&'
            && let Some(length) = control_reference_length(chars.as_str())
        {
            fixed.push(' ');
            chars = chars.as_str().get(length..).unwrap_or_default().chars();
        } else {
            fixed.push(if is_control_char(c) { ' ' } else { c });
        }
    }
    fixed
}

/// Length of a reference to a control character without its '&'. References of more than four
/// hexadecimal or five decimal digits do not count, and "&#x;" is a reference to zero.
fn control_reference_length(text: &str) -> Option<usize> {
    let reference = text.strip_prefix('#')?;
    let (digits, radix, max_digits, min_digits) = match reference.strip_prefix('x') {
        Some(digits) => (digits, 16, 4, 0),
        None => (reference, 10, 5, 1),
    };
    let mut code: u32 = 0;
    let mut count = 0;
    for c in digits.chars() {
        if let Some(digit) = c.to_digit(radix) {
            code = code * radix + digit;
            count += 1;
            if count > max_digits {
                return None;
            }
        } else {
            // the original casts to a 16-bit char
            let is_control = char::from_u32(u32::from(code as u16)).is_some_and(is_control_char);
            let prefix = text.len() - digits.len();
            return (c == ';' && count >= min_digits && is_control).then_some(prefix + count + 1);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_references_to_control_characters() {
        let cases = [
            ("a&#1;b&#x1F;c&#9;d&#xD;e", "a b c&#9;d&#xD;e"),
            ("&#x;&#;&#x0000;&#x00000;", " &#; &#x00000;"),
            ("&#65537;&#065537;", " &#065537;"),
            ("&&#1;&#&#1;&#x&#1;", "& &# &#x "),
            ("\u{1}\u{7F}\t\r\n&#127;&#1", "  \t\r\n &#1"),
        ];
        for (text, expected) in cases {
            assert_eq!(fix_ascii_controls(text), expected);
        }
    }
}
