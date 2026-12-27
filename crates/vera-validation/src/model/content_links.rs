// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! Where the objects of this module lead to the page content.

use std::rc::Rc;

use vera_parser::Error;
use vera_parser::cos::CosObject;

use super::content::{self, InheritedState, page_resources_handler};
use super::x_object::XForm;
use super::{ModelResult, Object, ValidationContext, color};
use crate::pd::color::PdColorSpace;
use crate::pd::image::PdXForm;
use crate::pd::page::PdPage;
use crate::pd::resources::PdResourcesHandler;

/// An object of the page content after it was searched for transparency.
#[derive(Clone)]
pub struct ContentObject {
    pub object: Object,
    pub contains_transparency: bool,
}

/// `GFPDPage.parseContentStream()`: `None` for a page without content.
pub fn page_content_stream(
    page: &PdPage,
    context: &mut ValidationContext,
) -> ModelResult<Option<ContentObject>> {
    let Some(stream) = content::page_content_stream(page, context)? else {
        return Ok(None);
    };
    Ok(Some(ContentObject {
        contains_transparency: stream.contains_transparency(context)?,
        object: stream,
    }))
}

/// For the annotations of a page, called before the first of them is searched.
pub(super) fn annotation_resources_handler(
    page: &PdPage,
    context: &mut ValidationContext,
) -> Rc<PdResourcesHandler> {
    context.content.clear_open_streams();
    page_resources_handler(page, context)
}

/// `GFPDAnnot.addAppearance`: `PDXForm` for the stream of an appearance.
pub(super) fn annotation_appearance(
    stream: CosObject,
    handler: &PdResourcesHandler,
    context: &mut ValidationContext,
) -> ModelResult<ContentObject> {
    let form = XForm::new(PdXForm::new(stream), handler, InheritedState::None, context)?;
    Ok(ContentObject {
        contains_transparency: form.contains_transparency(context)?,
        object: Rc::new(form),
    })
}

pub(super) fn color_space_object(
    color_space: &PdColorSpace,
    context: &mut ValidationContext,
) -> ModelResult<Object> {
    let object = color::color_space_object(Some(color_space), context)?;
    Ok(object.ok_or(Error::runtime("null instead of a color space"))?)
}
