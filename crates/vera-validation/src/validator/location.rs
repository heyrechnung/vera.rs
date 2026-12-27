// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/pdfa/validation/validators/BaseValidator.java, org/verapdf/pdfa/results/LocationImpl.java
//! The path that leads from the document to an object.

use std::cell::Cell;
use std::rc::Rc;

/// One step of the path. Steps share their parents, so the memory for a run
/// does not grow with the depth of the paths.
pub(super) struct Location {
    parent: Option<Rc<Location>>,
    link: &'static str,
    index: usize,
    id: Option<Rc<str>>,
    extra: Option<String>,
    live: Rc<Cell<usize>>,
}

impl Location {
    /// `live` counts the locations that are in use.
    pub fn root(live: &Rc<Cell<usize>>) -> Rc<Location> {
        live.set(live.get() + 1);
        Rc::new(Location {
            parent: None,
            link: "root",
            index: 0,
            id: None,
            extra: None,
            live: Rc::clone(live),
        })
    }

    pub fn child(
        parent: &Rc<Location>,
        link: &'static str,
        index: usize,
        id: Option<Rc<str>>,
        extra: Option<String>,
    ) -> Rc<Location> {
        parent.live.set(parent.live.get() + 1);
        Rc::new(Location {
            parent: Some(Rc::clone(parent)),
            link,
            index,
            id,
            extra,
            live: Rc::clone(&parent.live),
        })
    }

    /// `root/document[0]/pages[1](8 0 obj PDPage)`
    pub fn path(&self) -> String {
        let mut steps = Vec::new();
        let mut current = Some(self);
        while let Some(step) = current {
            steps.push(step);
            current = step.parent.as_deref();
        }
        let mut path = String::new();
        for step in steps.into_iter().rev() {
            if step.parent.is_some() {
                path.push_str(&format!("/{}[{}]", step.link, step.index));
            } else {
                path.push_str(step.link);
            }
            if let Some(id) = &step.id {
                path.push_str(&format!("({id})"));
            }
            if let Some(extra) = &step.extra {
                path.push_str(&format!("{{{extra}}}"));
            }
        }
        path
    }

    pub fn path_length(&self) -> usize {
        let mut length = 0;
        let mut current = Some(self);
        while let Some(step) = current {
            let id = step.id.as_ref().map_or(0, |id| id.len());
            let extra = step.extra.as_ref().map_or(0, String::len);
            length += step.link.len() + id + extra;
            current = step.parent.as_deref();
        }
        length
    }
}

/// Releases a long chain step by step instead of recursively.
impl Drop for Location {
    fn drop(&mut self) {
        self.live.set(self.live.get() - 1);
        let mut next = self.parent.take();
        while let Some(parent) = next {
            next = Rc::into_inner(parent).and_then(|mut parent| parent.parent.take());
        }
    }
}

/// `LocationImpl.fromValues` removes the hash codes from font IDs. It puts the
/// four letters after the first match in the place of every match.
pub(super) fn remove_hash_codes(path: &str) -> String {
    let mut result = String::new();
    let mut first_letters = None;
    let mut rest = path;
    while let Some(open) = rest.find('(') {
        let (before, tail) = rest.split_at(open + 1);
        result.push_str(before);
        rest = tail;
        if let Some((letters, after)) = hash_code(tail) {
            result.push_str(first_letters.get_or_insert(letters));
            rest = after;
        }
    }
    result.push_str(rest);
    result
}

/// `[0-9]{1,} ([a-zA-Z]{4})`: the letters and what follows them.
fn hash_code(text: &str) -> Option<(&str, &str)> {
    let after_digits = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let letters = after_digits.strip_prefix(' ')?;
    let is_match = after_digits.len() < text.len()
        && letters.len() >= 4
        && letters.bytes().take(4).all(|c| c.is_ascii_alphabetic());
    is_match.then(|| letters.split_at(4))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Expected values come from LocationImpl.fromValues of the original.
    #[test]
    fn repeats_the_letters_of_the_first_hash_code() {
        for (path, expected) in [
            ("root/a[0](12 0 obj X)", "root/a[0](12 0 obj X)"),
            ("root/a[0](123 Aria)", "root/a[0](Aria)"),
            (
                "root/a[0](12 abcd obj)/b[0](13 wxyz)",
                "root/a[0](abcd obj)/b[0](abcd)",
            ),
            ("((1 abcdef", "((abcdef"),
            ("(1 abc(2 defg", "(1 abc(defg"),
            ("(1  abcd)( abcd)", "(1  abcd)( abcd)"),
        ] {
            assert_eq!(remove_hash_codes(path), expected);
        }
    }

    #[test]
    fn releases_deep_paths_without_recursion() {
        let live = Rc::default();
        let mut location = Location::root(&live);
        for index in 0..1_000_000 {
            location = Location::child(&location, "a", index, None, None);
        }
        assert_eq!(location.path_length(), 1_000_004);
        assert_eq!(live.get(), 1_000_001);
        drop(location);
        assert_eq!(live.get(), 0);
    }
}
