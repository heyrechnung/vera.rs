// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/actions

use vera_parser::cos::{CosObject, CosType, Name};

use super::document::{array_items, typed_key};

#[derive(Debug, Clone)]
pub struct PdAction {
    object: CosObject,
}

impl PdAction {
    pub fn new(object: CosObject) -> Self {
        PdAction { object }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// The entry `S`.
    pub fn subtype(&self) -> Option<Name> {
        self.object.name_key("S")
    }

    pub fn next(&self) -> Vec<PdAction> {
        match typed_key(&self.object, "Next", CosType::Dictionary) {
            Some(next) => vec![PdAction::new(next)],
            None => array_items(&self.object, "Next")
                .into_iter()
                .filter(|item| item.cos_type() == CosType::Dictionary)
                .map(PdAction::new)
                .collect(),
        }
    }

    /// The entry `N`.
    pub fn n(&self) -> Option<Name> {
        self.object.name_key("N")
    }
}

/// What additional actions belong to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionTrigger {
    Annotation,
    WidgetAnnotation,
    Catalog,
    FormField,
    Page,
}

/// `PDAbstractAdditionalActions` and its subclasses.
#[derive(Debug, Clone)]
pub struct PdAdditionalActions {
    object: CosObject,
    trigger: ActionTrigger,
}

impl PdAdditionalActions {
    pub fn new(object: CosObject, trigger: ActionTrigger) -> Self {
        PdAdditionalActions { object, trigger }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// `getActions()` without the null entries for missing actions.
    pub fn actions(&self) -> Vec<PdAction> {
        let names: &[&str] = match self.trigger {
            ActionTrigger::Annotation | ActionTrigger::WidgetAnnotation => {
                &["E", "X", "D", "U", "Fo", "Bl", "PO", "PC", "PV", "PI"]
            }
            ActionTrigger::Catalog => &["WC", "WS", "DS", "WP", "DP"],
            ActionTrigger::FormField => &["K", "F", "V", "C"],
            ActionTrigger::Page => &["O", "C"],
        };
        names
            .iter()
            .filter_map(|name| typed_key(&self.object, name, CosType::Dictionary))
            .map(PdAction::new)
            .collect()
    }

    pub fn parent_type(&self) -> &'static str {
        match self.trigger {
            ActionTrigger::Annotation => "Annot",
            ActionTrigger::WidgetAnnotation => "WidgetAnnot",
            ActionTrigger::Catalog => "Catalog",
            ActionTrigger::FormField => "FormField",
            ActionTrigger::Page => "Page",
        }
    }
}
