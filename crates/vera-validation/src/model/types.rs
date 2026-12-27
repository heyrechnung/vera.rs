// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-model v1.30.4: the generated ModelHelper

/// A type of the object model with everything the validator needs to walk it.
#[derive(Debug)]
pub struct ModelType {
    pub name: &'static str,
    /// `getSuperTypes()`, the nearest first.
    pub super_types: &'static [&'static str],
    /// `getLinks()` in the order of the original.
    pub links: &'static [&'static str],
    /// The properties that expressions of the PDF/A profiles read, in the
    /// order of `getProperties()`.
    pub properties: &'static [&'static str],
}

include!(concat!(env!("OUT_DIR"), "/model_types.rs"));

impl ModelType {
    /// Every type that can occur in a PDF/A validation, sorted by name.
    pub fn all() -> &'static [ModelType] {
        &MODEL_TYPES
    }

    pub fn by_name(name: &str) -> Option<&'static ModelType> {
        Self::index_of(name).map(|index| &MODEL_TYPES[index])
    }

    pub(crate) fn index_of(name: &str) -> Option<usize> {
        MODEL_TYPES
            .binary_search_by(|model_type| model_type.name.cmp(name))
            .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_are_sorted_and_complete() {
        assert!(ModelType::all().is_sorted_by(|a, b| a.name < b.name));
        for model_type in ModelType::all() {
            for super_type in model_type.super_types {
                assert!(ModelType::by_name(super_type).is_some(), "{super_type}");
            }
        }
    }

    #[test]
    fn page_keeps_the_original_link_order() {
        let page = ModelType::by_name("PDPage").unwrap();
        assert_eq!(page.super_types, ["PDObject", "Object"]);
        assert_eq!(
            page.links[..6],
            [
                "outputIntents",
                "AA",
                "transparencyColorSpace",
                "contentStream",
                "annots",
                "parentTransparencyColorSpace"
            ]
        );
        assert_eq!(
            page.properties,
            [
                "containsPresSteps",
                "containsTransparency",
                "containsGroupCS",
                "containsAA",
                "outputColorSpace"
            ]
        );
    }
}
