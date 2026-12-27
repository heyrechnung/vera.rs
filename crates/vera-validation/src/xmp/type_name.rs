// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/model/tools/xmp/ValidatorsContainer.java

/// The array types in the order in which the original looks for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArrayType {
    Bag,
    Alt,
    Seq,
}

const ARRAY_TYPES: [(ArrayType, &str); 3] = [
    (ArrayType::Bag, "bag"),
    (ArrayType::Alt, "alt"),
    (ArrayType::Seq, "seq"),
];

/// `getSimplifiedType`: "Open Choice of Text" becomes "text", "Bag" becomes "bag text".
pub(super) fn simplified_type(name: &str) -> String {
    let name = remove_choices(&name.to_lowercase());
    let name = name.trim_matches(|c| c <= ' ');
    if name.is_empty() {
        "text".to_owned()
    } else if !name.ends_with("lang alt")
        && ARRAY_TYPES.iter().any(|(_, array)| name.ends_with(array))
    {
        format!("{name} text")
    } else {
        name.to_owned()
    }
}

/// The parts of "bag text". The type of the items is not simplified again.
pub(super) fn split_array_type(simplified: &str) -> Option<(ArrayType, &str)> {
    ARRAY_TYPES.into_iter().find_map(|(array_type, name)| {
        let item_type = simplified.strip_prefix(name)?.strip_prefix(' ')?;
        Some((array_type, item_type))
    })
}

/// Replaces `(open |closed )?(choice |choice$)(of )?` by nothing.
fn remove_choices(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if let Some(after) = strip_choice(rest) {
            rest = after;
        } else {
            result.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    result
}

fn strip_choice(text: &str) -> Option<&str> {
    let choice = text
        .strip_prefix("open ")
        .or_else(|| text.strip_prefix("closed "))
        .unwrap_or(text);
    let after = choice.strip_prefix("choice")?;
    if let Some(after) = after.strip_prefix(' ') {
        return Some(after.strip_prefix("of ").unwrap_or(after));
    }
    // "$" also matches before a line break at the end of the text.
    matches!(
        after,
        "" | "\n" | "\r\n" | "\r" | "\u{85}" | "\u{2028}" | "\u{2029}"
    )
    .then_some(after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplifies_type_names() {
        for (name, expected) in [
            ("Text", "text"),
            ("", "text"),
            ("Open Choice of Text", "text"),
            ("closed choice", "text"),
            ("Bag", "bag text"),
            ("Bag Closed Choice", "bag text"),
            ("Seq open Choice of Integer", "seq integer"),
            ("Lang Alt", "lang alt"),
            ("Bag Lang Alt", "bag lang alt"),
            ("Choice of", "of"),
            ("choichoice ce ", "choice"),
            ("choices", "choices"),
            ("open choice\r\n", "text"),
            ("choice\nx", "choice\nx"),
            ("MyBag", "mybag text"),
        ] {
            assert_eq!(simplified_type(name), expected, "{name:?}");
        }
    }
}
