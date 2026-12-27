// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDXObject.java

//! Form and image XObjects.

mod form;
mod image;
mod inline_image;
mod jpeg2000;

pub(crate) use form::XForm;
pub(crate) use image::XImage;
pub(crate) use inline_image::inline_image_object;

use std::rc::Rc;

use vera_parser::Result;
use vera_parser::cos::{CosObject, Name};

use super::content::{GraphicsState, InheritedState};
use super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use crate::model::common::{knows_key, object_id, unknown_link, unknown_property};
use crate::pd::image::PdXObject;
use crate::pd::resources::PdResourcesHandler;

#[derive(Clone)]
pub(crate) enum XObject {
    Form(Rc<XForm>),
    Image(Rc<XImage>),
    PostScript(Object),
}

/// `getTypedPDXObject`: what the operator `Do` paints.
pub(crate) fn x_object(
    x_object: PdXObject,
    handler: &Rc<PdResourcesHandler>,
    state: &Rc<GraphicsState>,
    context: &mut ValidationContext,
) -> Result<XObject> {
    Ok(match x_object {
        PdXObject::Form(form) => {
            let inherited = InheritedState::Fixed(Rc::clone(state));
            XObject::Form(Rc::new(XForm::new(form, handler, inherited, context)?))
        }
        PdXObject::Image(image) => {
            let fill = state.fill.color_space.clone();
            XObject::Image(Rc::new(XImage::new(image, Rc::clone(handler), fill)))
        }
        PdXObject::PostScript(object) => XObject::PostScript(Rc::new(PostScript(object))),
    })
}

impl XObject {
    pub fn object(&self) -> Object {
        match self {
            XObject::Form(form) => Rc::clone(form) as Object,
            XObject::Image(image) => Rc::clone(image) as Object,
            XObject::PostScript(object) => Rc::clone(object),
        }
    }

    pub fn contains_transparency(&self, context: &mut ValidationContext) -> ModelResult<bool> {
        match self {
            XObject::Form(form) => form.contains_transparency(context),
            XObject::Image(image) => Ok(image.contains_transparency()),
            XObject::PostScript(_) => Ok(false),
        }
    }
}

/// The properties of `PDXObject`.
fn x_object_property(object: &CosObject, object_type: &str, name: &str) -> ModelResult<Value> {
    match name {
        "Subtype" => Ok(object.name_key("Subtype").as_ref().map(Name::value).into()),
        "containsOPI" => Ok(knows_key(object, "OPI").into()),
        "containsSMask" => Ok(knows_key(object, "SMask").into()),
        _ => unknown_property(object_type, name),
    }
}

const POST_SCRIPT: &str = "PDXObject";

struct PostScript(CosObject);

impl ModelObject<ValidationContext> for PostScript {
    fn object_type(&self) -> &'static str {
        POST_SCRIPT
    }

    fn id(&self) -> Option<String> {
        object_id(&self.0, POST_SCRIPT)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        x_object_property(&self.0, POST_SCRIPT, name)
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(POST_SCRIPT, name)
    }
}
