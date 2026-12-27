// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDXForm.java

use std::cell::OnceCell;
use std::rc::Rc;

use vera_parser::Result;
use vera_parser::cos::Name;

use super::x_object_property;
use crate::model::color::{group_object, transparency_color_space_object};
use crate::model::common::{knows_key, optional_link, unknown_link};
use crate::model::content::{ContentStream, InheritedState};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use crate::pd::color::{PdColorSpace, PdColorSpaceKind};
use crate::pd::image::PdXForm;
use crate::pd::resources::PdResourcesHandler;
use crate::pd::structure::StructureElementAccessObject;

const TYPE: &str = "PDXForm";

pub(crate) struct XForm {
    form: PdXForm,
    handler: Rc<PdResourcesHandler>,
    inherited: InheritedState,
    blending_color_space: Option<PdColorSpace>,
    stream: OnceCell<Rc<ContentStream>>,
}

impl XForm {
    /// `handler` is the one of the content that uses the form.
    pub fn new(
        form: PdXForm,
        handler: &PdResourcesHandler,
        inherited: InheritedState,
        context: &mut ValidationContext,
    ) -> Result<Self> {
        let resources = form.resources(&mut context.caches);
        let handler = handler.extended_resources(resources, &mut context.caches);
        Ok(XForm {
            blending_color_space: blending_color_space(&form, context)?,
            form,
            handler: Rc::new(handler),
            inherited,
            stream: OnceCell::new(),
        })
    }

    /// Reads the content even if the group alone decides.
    pub fn contains_transparency(&self, context: &mut ValidationContext) -> ModelResult<bool> {
        let content = self.stream().contains_transparency(context)?;
        Ok(content || is_transparency_group(&self.form))
    }

    /// See [`ContentStream::set_repeated`].
    pub fn set_repeated(&self) {
        self.stream().set_repeated();
    }

    fn stream(&self) -> &Rc<ContentStream> {
        self.stream.get_or_init(|| {
            Rc::new(ContentStream::new(
                Some(self.form.contents().clone()),
                Rc::clone(&self.handler),
                self.inherited.clone(),
                StructureElementAccessObject::new(self.form.object()),
            ))
        })
    }
}

fn is_transparency_group(form: &PdXForm) -> bool {
    let subtype = form.group().and_then(|group| group.subtype());
    subtype.is_some_and(|subtype| subtype == "Transparency")
}

/// `getBlendingColorSpace()`: `None` also if the form inherits the color space
/// because the current one replaces its device color space.
fn blending_color_space(
    form: &PdXForm,
    context: &mut ValidationContext,
) -> Result<Option<PdColorSpace>> {
    let group = form.group().filter(|group| group.is_isolated());
    let Some(group) = group.filter(|_| is_transparency_group(form)) else {
        return Ok(None);
    };
    let color_space = group.color_space(None, &mut context.caches)?;
    let current = context.content.current_transparency_color_space();
    Ok(color_space
        .filter(|color_space| current.is_none_or(|current| !is_replaced_by(color_space, current))))
}

fn is_replaced_by(color_space: &PdColorSpace, current: &PdColorSpace) -> bool {
    let is_icc_based = |number_of_components| {
        matches!(current.kind(), PdColorSpaceKind::IccBased(_))
            && current.number_of_components() == number_of_components
    };
    match color_space.kind() {
        PdColorSpaceKind::DeviceRgb => {
            matches!(
                current.kind(),
                PdColorSpaceKind::CalRgb(_) | PdColorSpaceKind::Lab(_)
            ) || is_icc_based(3)
        }
        PdColorSpaceKind::DeviceCmyk => is_icc_based(4),
        PdColorSpaceKind::DeviceGray => {
            matches!(current.kind(), PdColorSpaceKind::CalGray(_)) || is_icc_based(1)
        }
        _ => false,
    }
}

impl ModelObject<ValidationContext> for XForm {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        let object = self.form.object();
        match name {
            "Subtype2" => Ok(self.form.subtype2().as_ref().map(Name::value).into()),
            "containsPS" => Ok(knows_key(object, "PS").into()),
            "containsRef" => Ok(knows_key(object, "Ref").into()),
            _ => x_object_property(object, TYPE, name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "Group" => {
                let resources = self.handler.object_resources().cloned();
                optional_link(
                    self.form
                        .group()
                        .map(|group| group_object(group, resources)),
                )
            }
            "contentStream" => {
                self.stream().contains_transparency(context)?;
                optional_link(Some(Rc::clone(self.stream()) as Object))
            }
            "transparencyColorSpace" => {
                let color_space = self.blending_color_space.clone();
                optional_link(
                    color_space
                        .map(|color_space| transparency_color_space_object(Some(color_space))),
                )
            }
            // the object holds the color space around the form
            "parentTransparencyColorSpace" => {
                let Some(color_space) = &self.blending_color_space else {
                    return Ok(Vec::new());
                };
                let content = &mut context.content;
                let current = content.current_transparency_color_space().cloned();
                content.set_current_transparency_color_space(Some(color_space.clone()));
                optional_link(Some(transparency_color_space_object(current)))
            }
            _ => unknown_link(TYPE, name),
        }
    }
}
