// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! Content streams, their operators and the graphics state.

mod byte_stream;
mod char_procs;
mod content_stream;
mod graphics_state;
mod marked_content;
mod operator;
mod operator_list;
mod operator_parser;
mod operator_type;
mod state;
mod transparency;

pub(crate) use content_stream::ContentStream;
pub(crate) use graphics_state::{GraphicsState, InheritedState};
pub use state::ContentState;

use std::rc::Rc;

use vera_parser::cos::{CosObject, CosString, CosType, CosValue};

use super::ValidationContext;
use crate::pd::page::PdPage;
use crate::pd::resources::{PdResources, PdResourcesHandler};
use crate::pd::structure::StructureElementAccessObject;

/// A new `PDResourcesHandler` of `page`, for its content or its annotations.
pub(crate) fn page_resources_handler(
    page: &PdPage,
    context: &mut ValidationContext,
) -> Rc<PdResourcesHandler> {
    let resources = page.resources().cloned();
    let resources = resources.map(|object| PdResources::new(object, &mut context.caches));
    let inherited = page.is_inherited_resources();
    Rc::new(PdResourcesHandler::for_page(
        resources,
        inherited,
        &mut context.caches,
    ))
}

/// `GFPDPage.parseContentStream`: the content has been read when this returns.
pub(crate) fn page_content_stream(
    page: &PdPage,
    context: &mut ValidationContext,
) -> super::ModelResult<Option<Rc<ContentStream>>> {
    let Some(contents) = page.content() else {
        return Ok(None);
    };
    context.content.clear_open_streams();
    let handler = page_resources_handler(page, context);
    let stream = Rc::new(ContentStream::new(
        Some(contents),
        handler,
        InheritedState::None,
        StructureElementAccessObject::new(page.object()),
    ));
    stream.contains_transparency(context)?;
    Ok(Some(stream))
}

/// `getStrings` of a text operator: its first operand is a string or an array
/// with strings.
fn text_strings(operand: Option<&CosObject>) -> Vec<Rc<CosString>> {
    let string = |object: &CosObject| match object.direct_base().value() {
        CosValue::String(string) => Some(Rc::new(CosString::clone(string))),
        _ => None,
    };
    let Some(operand) = operand else {
        return Vec::new();
    };
    match operand.cos_type() {
        CosType::Array => match operand.direct_base().as_array() {
            Some(array) => array.items().iter().filter_map(string).collect(),
            None => Vec::new(),
        },
        _ => string(operand).into_iter().collect(),
    }
}
