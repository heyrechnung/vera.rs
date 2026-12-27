// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/pd/GFPDPage.java

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use vera_parser::cos::CosObject;

use super::super::color::{group_object, resources_object, transparency_color_space_object};
use super::super::common::{knows_key, link, object_id, optional_link, unknown_link};
use super::super::content_links::{
    ContentObject, annotation_resources_handler, page_content_stream,
};
use super::super::{
    Links, ModelError, ModelObject, ModelResult, Object, ValidationContext, Value, cos,
};
use super::action::additional_actions_link;
use super::annotation::Annotation;
use super::object_property;
use super::output_intent::{output_color_space, output_intents_link};
use crate::Specification;
use crate::pd::color::PdColorSpace;
use crate::pd::group::PdGroup;
use crate::pd::output_intent::PdOutputIntent;
use crate::pd::page::PdPage;
use crate::pd::resources::PdResources;

const PAGE: &str = "PDPage";

/// `parseAnnotations` has searched the annotations for transparency.
struct PageAnnotations {
    objects: Vec<Rc<Annotation>>,
    contains_transparency: ModelResult<bool>,
}

struct Page {
    page: Arc<PdPage>,
    /// The color space of a transparency group.
    blending_color_space: Option<PdColorSpace>,
    content: RefCell<Option<Option<ContentObject>>>,
    annotations: OnceCell<PageAnnotations>,
}

pub(super) fn page_object(
    page: Arc<PdPage>,
    context: &mut ValidationContext,
) -> ModelResult<Object> {
    let group = page.group().map(PdGroup::new);
    let blending_color_space = match group {
        Some(group) if group.subtype().is_some_and(|name| name == "Transparency") => {
            group.color_space(None, &mut context.caches)?
        }
        _ => None,
    };
    Ok(Rc::new(Page {
        page,
        blending_color_space,
        content: RefCell::new(None),
        annotations: OnceCell::new(),
    }))
}

fn page_resources(page: &PdPage, context: &mut ValidationContext) -> Option<PdResources> {
    let object = page.resources()?.clone();
    Some(PdResources::new(object, &mut context.caches))
}

impl Page {
    fn output_intents(&self, context: &ValidationContext) -> Vec<PdOutputIntent> {
        if context.flavour.specification() == Specification::Iso19005_4 {
            self.page.output_intents()
        } else {
            Vec::new()
        }
    }

    fn content(&self, context: &mut ValidationContext) -> ModelResult<Option<ContentObject>> {
        if let Some(content) = self.content.borrow().as_ref() {
            return Ok(content.clone());
        }
        let content = page_content_stream(&self.page, context)?;
        Ok(self.content.borrow_mut().insert(content).clone())
    }

    fn annotations(&self, context: &mut ValidationContext) -> ModelResult<&PageAnnotations> {
        if let Some(annotations) = self.annotations.get() {
            return Ok(annotations);
        }
        let handler = annotation_resources_handler(&self.page, context);
        let mut contains_transparency = Ok(false);
        let mut objects = Vec::new();
        for annotation in self.page.annotations() {
            let annotation = Annotation::new(annotation, Rc::clone(&handler));
            let found = annotation.contains_transparency(context);
            contains_transparency = match (contains_transparency, found) {
                (Ok(before), Ok(found)) => Ok(before | found),
                (Err(ModelError::Failed(error)), _) | (_, Err(ModelError::Failed(error))) => {
                    return Err(error.into());
                }
                (Err(reason), _) | (_, Err(reason)) => Err(reason),
            };
            objects.push(Rc::new(annotation));
        }
        Ok(self.annotations.get_or_init(|| PageAnnotations {
            objects,
            contains_transparency,
        }))
    }

    fn contains_transparency(&self, context: &mut ValidationContext) -> ModelResult<Value> {
        self.enter_blending_color_space(context);
        let content = self.content(context);
        let annotations = self.annotations(context)?.contains_transparency.clone()?;
        let content = content?.is_some_and(|content| content.contains_transparency);
        Ok((content || annotations).into())
    }

    fn enter_blending_color_space(&self, context: &mut ValidationContext) {
        let color_space = self.blending_color_space.clone();
        context
            .content
            .set_current_transparency_color_space(color_space);
    }

    fn contains_group_color_space(&self, context: &mut ValidationContext) -> ModelResult<Value> {
        Ok(match self.page.group() {
            Some(group) => PdGroup::new(group)
                .color_space(None, &mut context.caches)?
                .is_some()
                .into(),
            None => false.into(),
        })
    }
}

fn bbox_link(array: Option<CosObject>) -> Links {
    optional_link(array.map(|array| cos::bbox(&array)))
}

impl ModelObject<ValidationContext> for Page {
    fn object_type(&self) -> &'static str {
        PAGE
    }

    fn id(&self) -> Option<String> {
        object_id(self.page.object(), PAGE)
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "containsPresSteps" => Ok(self.page.contains_pres_steps().into()),
            "containsTransparency" => self.contains_transparency(context),
            "containsGroupCS" => self.contains_group_color_space(context),
            "containsAA" => Ok(knows_key(self.page.object(), "AA").into()),
            "outputColorSpace" => output_color_space(&self.output_intents(context), context),
            _ => object_property(PAGE, self.page.object(), name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "outputIntents" => output_intents_link(self.output_intents(context)),
            "AA" => additional_actions_link(self.page.additional_actions()),
            "transparencyColorSpace" => match &self.blending_color_space {
                Some(color_space) => {
                    let color_space = Some(color_space.clone());
                    link(transparency_color_space_object(color_space))
                }
                None => Ok(Vec::new()),
            },
            "contentStream" => optional_link(self.content(context)?.map(|content| content.object)),
            "annots" => {
                let annotations = self.annotations(context)?.objects.iter();
                Ok(annotations
                    .map(|annotation| Some(Rc::clone(annotation) as Object))
                    .collect())
            }
            "parentTransparencyColorSpace" => match &self.blending_color_space {
                Some(_) => {
                    self.enter_blending_color_space(context);
                    link(transparency_color_space_object(None))
                }
                None => Ok(Vec::new()),
            },
            "Group" => match self.page.group() {
                Some(group) => {
                    let resources = page_resources(&self.page, context);
                    link(group_object(PdGroup::new(group), resources))
                }
                None => Ok(Vec::new()),
            },
            "MediaBox" => bbox_link(self.page.cos_media_box()?),
            "CropBox" => bbox_link(self.page.cos_crop_box()?),
            "BleedBox" => bbox_link(self.page.cos_bleed_box()),
            "TrimBox" => bbox_link(self.page.cos_trim_box()),
            "ArtBox" => bbox_link(self.page.cos_art_box()),
            "resources" => match page_resources(&self.page, context) {
                Some(resources) => link(resources_object(resources)),
                None => Ok(Vec::new()),
            },
            _ => unknown_link(PAGE, name),
        }
    }
}
