// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDContentStream.java

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use vera_parser::cos::{CosObject, CosType, FilterFlags, Name};
use vera_parser::parser::{ContentTokens, PdfStreamParser};
use vera_parser::stream::{ByteStream, ConcatenatedStream};
use vera_parser::{Error, Result};

use super::byte_stream::{CountingStream, EmptyStream};
use super::graphics_state::InheritedState;
use super::operator_list::{OperatorList, OperatorListBuilder, Operators};
use super::operator_parser::OperatorParser;
use crate::model::color::resources_object;
use crate::model::common::{object_id, optional_link, unknown_link, unknown_property};
use crate::model::{Link, Links, ModelError, ModelObject, ModelResult, ValidationContext, Value};
use crate::pd::resources::PdResourcesHandler;
use crate::pd::structure::StructureElementAccessObject;

const TYPE: &str = "PDContentStream";
const STREAM_STEPS: u64 = 8;
const BYTES_PER_STEP: u64 = 64;
/// Estimated bytes of an open stream without its operators, with the graphics
/// state it starts with.
const STREAM_BYTES: usize = 2500;

/// The content of a page, form, tiling pattern or Type 3 glyph.
pub(crate) struct ContentStream {
    contents: Option<CosObject>,
    handler: Rc<PdResourcesHandler>,
    inherited: InheritedState,
    access: Rc<StructureElementAccessObject>,
    content: RefCell<Option<Content>>,
    is_repeated: Cell<bool>,
}

#[derive(Clone)]
pub(super) struct Content {
    /// `None` for a repeated stream.
    pub operators: Option<Rc<OperatorList>>,
    pub contains_transparency: bool,
}

impl Content {
    fn empty(context: &ValidationContext) -> Self {
        let tokens = ContentTokens::new(context.document.budget());
        Content {
            operators: Some(Rc::new(OperatorListBuilder::default().finish(tokens))),
            contains_transparency: false,
        }
    }
}

impl ContentStream {
    pub fn new(
        contents: Option<CosObject>,
        handler: Rc<PdResourcesHandler>,
        inherited: InheritedState,
        access: StructureElementAccessObject,
    ) -> Self {
        ContentStream {
            contents,
            handler,
            inherited,
            access: Rc::new(access),
            content: RefCell::new(None),
            is_repeated: Cell::new(false),
        }
    }

    /// Call it if an earlier operator of the same content uses this stream too.
    /// The validation reaches the stream there and skips every later object
    /// with the same ID, so the operators do not have to stay in memory.
    pub fn set_repeated(&self) {
        let has_id = self.contents.as_ref().and_then(CosObject::object_key);
        self.is_repeated.set(has_id.is_some());
    }

    /// `isContainsTransparency()`: reads the stream if that did not happen yet.
    pub fn contains_transparency(&self, context: &mut ValidationContext) -> ModelResult<bool> {
        Ok(self.content(context)?.contains_transparency)
    }

    fn operators(&self, context: &mut ValidationContext) -> ModelResult<Operators> {
        match self.content(context)?.operators {
            Some(operators) => Ok(Operators::new(operators)),
            None => Err(Error::runtime("a repeated content stream has no operators").into()),
        }
    }

    fn content(&self, context: &mut ValidationContext) -> ModelResult<Content> {
        if let Some(content) = &*self.content.borrow() {
            return Ok(content.clone());
        }
        let mut content = self.read(context)?;
        if self.is_repeated.get() {
            content.operators = None;
        }
        *self.content.borrow_mut() = Some(content.clone());
        Ok(content)
    }

    /// `parseOperators()`. A stream that is used inside of itself is empty
    /// there.
    fn read(&self, context: &mut ValidationContext) -> ModelResult<Content> {
        let contents = self.contents.as_ref();
        let Some(contents) = contents
            .filter(|contents| matches!(contents.cos_type(), CosType::Stream | CosType::Array))
        else {
            return Ok(Content::empty(context));
        };
        let key = contents.object_key();
        if let Some(key) = key {
            if context.content.open_streams.contains(&key) {
                return Ok(Content::empty(context));
            }
            context.content.open_streams.push(key);
        }
        context.content.enter_stream()?;
        let content = self.read_operators(contents, context);
        context.content.leave_stream();
        match content {
            Ok(content) => {
                if key.is_some() && context.content.open_streams.last() == key.as_ref() {
                    context.content.open_streams.pop();
                }
                Ok(content)
            }
            Err(ModelError::Failed(error)) if error.is_io() => Ok(Content::empty(context)),
            Err(error) => Err(error),
        }
    }

    fn read_operators(
        &self,
        contents: &CosObject,
        context: &mut ValidationContext,
    ) -> ModelResult<Content> {
        let tokens = read_tokens(contents, context)?;
        tokens.memory().add(STREAM_BYTES)?;
        let (handler, inherited, access) = (&self.handler, &self.inherited, &self.access);
        let parser = OperatorParser::new(handler, inherited, access, context)?;
        parser.parse(tokens, context)
    }
}

pub(super) fn read_tokens(
    contents: &CosObject,
    context: &ValidationContext,
) -> Result<ContentTokens> {
    let budget = context.document.budget();
    budget.steps(STREAM_STEPS)?;
    let mut tokens = ContentTokens::new(budget);
    let Some(data) = decoded_data(contents)? else {
        return Ok(tokens);
    };
    let read_bytes = Arc::new(AtomicU64::new(0));
    let data = Box::new(CountingStream::new(data, &read_bytes));
    let mut parser = PdfStreamParser::new(data, budget)?;
    let mut counted = 0;
    while let Some(token) = parser.parse_next_token()? {
        tokens.push(&token)?;
        drop(token);
        parser.memory().release();
        let read = read_bytes.load(Ordering::Relaxed) / BYTES_PER_STEP;
        budget.steps(1 + read - counted)?;
        counted = read;
    }
    Ok(tokens)
}

fn decoded_data(contents: &CosObject) -> Result<Option<Box<dyn ByteStream>>> {
    let contents = contents.direct_base();
    let Some(array) = contents.as_array() else {
        return contents.data(FilterFlags::Decode);
    };
    let mut parts: Vec<CosObject> = Vec::new();
    let mut streams: Vec<Box<dyn ByteStream>> = Vec::new();
    for item in array.items() {
        let item = item.direct_base();
        let Some(data) = item.data(FilterFlags::Decode)? else {
            continue;
        };
        // all uses of a stream share one position, which is at the end by then
        if parts.iter().any(|part| part.same_object(&item)) {
            streams.push(Box::new(EmptyStream));
        } else {
            streams.push(data);
            parts.push(item);
        }
    }
    Ok(Some(Box::new(ConcatenatedStream::new(streams))))
}

impl ModelObject<ValidationContext> for ContentStream {
    fn object_type(&self) -> &'static str {
        TYPE
    }

    fn id(&self) -> Option<String> {
        object_id(self.contents.as_ref()?, TYPE)
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        let names = match name {
            "undefinedResourceNames" => self.handler.undefined_resource_names(&context.caches),
            "inheritedResourceNames" => self.handler.inherited_resource_names(&context.caches),
            _ => return unknown_property(TYPE, name),
        };
        let names: Vec<String> = names.iter().map(Name::value).collect();
        Ok(Some(names.join(",")).into())
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "operators" => Ok(self.operators(context)?.map(Some).collect()),
            "resources" => optional_link(
                self.handler
                    .object_resources()
                    .map(|resources| resources_object(resources.clone())),
            ),
            _ => unknown_link(TYPE, name),
        }
    }

    fn link(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Link> {
        match name {
            "operators" => Ok(Link::Sequence(Box::new(self.operators(context)?))),
            _ => self.linked_objects(name, context).map(Link::Objects),
        }
    }
}
