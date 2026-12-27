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
// Ported from veraPDF-library v1.30.4: xmp-core/src/main/java/org/verapdf/xmp/impl/Utils.java

use crate::consts::X_DEFAULT;

/// Converts the second subtag of a language tag to upper case and all others to lower case.
pub(crate) fn normalize_lang_value(value: &str) -> String {
    if value == X_DEFAULT {
        return value.to_owned();
    }
    let mut sub_tag = 1;
    let mut result = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '-' | '_' => {
                result.push('-');
                sub_tag += 1;
            }
            ' ' => {}
            _ if sub_tag == 2 => result.push(java_to_upper_case(c)),
            _ => result.push(java_to_lower_case(c)),
        }
    }
    result
}

/// `Character.toUpperCase(char)`, which maps to a single character and leaves surrogates alone.
fn java_to_upper_case(c: char) -> char {
    if c > '\u{FFFF}' {
        return c;
    }
    let mut mapped = c.to_uppercase();
    match (mapped.next(), mapped.next()) {
        (Some(upper), None) => upper,
        _ => match c {
            '\u{1F80}'..='\u{1FAF}' => char::from_u32(u32::from(c) | 8).unwrap_or(c),
            '\u{1FB3}' | '\u{1FC3}' | '\u{1FF3}' => char::from_u32(u32::from(c) + 9).unwrap_or(c),
            _ => c,
        },
    }
}

/// `Character.toLowerCase(char)`
fn java_to_lower_case(c: char) -> char {
    if c > '\u{FFFF}' {
        c
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

/// Whether this is a name without colon. The original looks at UTF-16 code units and rejects
/// surrogates.
pub(crate) fn is_xml_name_ns(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_none_or(|c| c != ':' && is_name_start_char(c))
        && chars.all(|c| c != ':' && is_name_char(c))
}

pub(crate) fn is_control_char(c: char) -> bool {
    matches!(c, '\0'..='\u{1F}' | '\u{7F}') && !matches!(c, '\t' | '\n' | '\r')
}

fn is_name_start_char(c: char) -> bool {
    matches!(c,
        ':' | 'A'..='Z' | '_' | 'a'..='z'
        | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}'
        | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}'
        | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}'
        | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}')
}

fn is_name_char(c: char) -> bool {
    is_name_start_char(c)
        || matches!(c,
            '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_language_tags() {
        let cases = [
            ("x-default", "x-default"),
            ("X-Default", "x-DEFAULT"),
            ("en_us", "en-US"),
            ("DE-de-X", "de-DE-x"),
            (" e n ", "en"),
            (
                "a-\u{1F80}\u{DF}\u{1FB3}\u{149}",
                "a-\u{1F88}\u{DF}\u{1FBC}\u{149}",
            ),
            ("\u{130}", "i"),
        ];
        for (value, expected) in cases {
            assert_eq!(normalize_lang_value(value), expected);
        }
    }
}
