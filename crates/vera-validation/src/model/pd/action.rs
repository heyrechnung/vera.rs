// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/pd/actions/{GFPDAction, GFPDNamedAction,
// GFPDGoToAction, GFPDGoToRemoteAction, GFPDRenditionAction, GFPDAdditionalActions}.java

use std::rc::Rc;

use vera_parser::cos::{CosType, Name};

use super::super::common::{all_links, object_id, optional_link, unknown_link};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use super::{object_property, plain_object};
use crate::pd::action::{PdAction, PdAdditionalActions};

const ADDITIONAL_ACTIONS: &str = "PDAdditionalActions";

pub(super) fn action_object(action: PdAction) -> Object {
    let subtype = action.subtype();
    let object_type = match subtype.as_ref().map(Name::as_bytes) {
        Some(b"Named") => "PDNamedAction",
        Some(b"GoTo") => "PDGoToAction",
        Some(b"GoToR") => "PDGoToRemoteAction",
        Some(b"Rendition") => "PDRenditionAction",
        _ => "PDAction",
    };
    Rc::new(Action {
        action,
        object_type,
    })
}

pub(super) fn additional_actions_link(actions: Option<PdAdditionalActions>) -> Links {
    optional_link(actions.map(|actions| Rc::new(AdditionalActions(actions)) as Object))
}

struct Action {
    action: PdAction,
    object_type: &'static str,
}

impl Action {
    fn media_clip(&self) -> Option<Object> {
        let clip = self.action.object().key("R")?.key("C")?;
        (clip.cos_type() == CosType::Dictionary).then(|| plain_object("PDMediaClip", clip))
    }
}

impl ModelObject<ValidationContext> for Action {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn id(&self) -> Option<String> {
        object_id(self.action.object(), self.object_type)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "S" => Ok(self.action.subtype().map(|name| name.value()).into()),
            "N" => Ok(self.action.n().map(|name| name.value()).into()),
            _ => object_property(self.object_type, self.action.object(), name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "Next" => all_links(self.action.next().into_iter().map(action_object)),
            "C" => optional_link(self.media_clip()),
            _ => unknown_link(self.object_type, name),
        }
    }
}

struct AdditionalActions(PdAdditionalActions);

impl ModelObject<ValidationContext> for AdditionalActions {
    fn object_type(&self) -> &'static str {
        ADDITIONAL_ACTIONS
    }

    fn id(&self) -> Option<String> {
        object_id(self.0.object(), ADDITIONAL_ACTIONS)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "parentType" => Ok(self.0.parent_type().into()),
            _ => object_property(ADDITIONAL_ACTIONS, self.0.object(), name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "Actions" => all_links(self.0.actions().into_iter().map(action_object)),
            _ => unknown_link(ADDITIONAL_ACTIONS, name),
        }
    }
}
