// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDType3Font.java

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use vera_parser::cos::{CosObject, CosType, CosValue};
use vera_parser::java::JavaHashMap;
use vera_parser::parser::TokenPosition;
use vera_parser::{Error, Result};

use super::content_stream::{ContentStream, read_tokens};
use super::graphics_state::{GraphicsState, InheritedState};
use crate::model::color::is_known_color_space;
use crate::model::{Links, ModelResult, Object, ValidationContext};
use crate::pd::font::{PdFont, PdType3Font};
use crate::pd::resources::{PdResources, PdResourcesHandler};
use crate::pd::structure::StructureElementAccessObject;

/// The streams in `CharProcs`, in the order of a `HashMap<String, ..>`.
pub(super) struct GlyphDescriptions {
    streams: JavaHashMap<String, CosObject>,
}

/// The path operators of a glyph.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct PaintedPath {
    fill: bool,
    stroke: bool,
}

/// The glyph descriptions of a Type 3 font as one text operator sees them.
pub(crate) struct CharProcs {
    font: PdFont,
    handler: Rc<PdResourcesHandler>,
    inherited: Rc<GraphicsState>,
    /// Those created so far.
    streams: RefCell<HashMap<String, Rc<ContentStream>>>,
}

impl CharProcs {
    pub fn new(
        font: &PdFont,
        handler: &PdResourcesHandler,
        inherited: Rc<GraphicsState>,
        context: &mut ValidationContext,
    ) -> Self {
        let resources = font
            .as_type3()
            .map(PdType3Font::resources)
            .unwrap_or_default();
        let resources = PdResources::new(resources, &mut context.caches);
        CharProcs {
            font: font.clone(),
            handler: Rc::new(handler.extended_resources(resources, &mut context.caches)),
            inherited,
            streams: RefCell::default(),
        }
    }

    /// The link `charStrings`
    pub fn char_strings(&self, context: &mut ValidationContext) -> Links {
        let descriptions = self.descriptions(context)?;
        Ok(descriptions
            .streams
            .iter()
            .map(|(name, char_proc)| Some(self.stream(name, char_proc, context) as Object))
            .collect())
    }

    /// `fontCheck`: reads the glyphs of all `codes`, even after a hit.
    pub fn contains_transparency(
        &self,
        codes: impl Iterator<Item = u8>,
        context: &mut ValidationContext,
    ) -> ModelResult<bool> {
        let descriptions = self.descriptions(context)?;
        let mut contains_transparency = false;
        for code in codes {
            let font = self.font.as_type3();
            let Some(name) = font.and_then(|font| font.char_name(i32::from(code))) else {
                continue;
            };
            if let Some(char_proc) = descriptions.streams.get(&name)
                && !self.is_plain(char_proc, context)
            {
                let stream = self.stream(&name, char_proc, context);
                contains_transparency |= stream.contains_transparency(context)?;
            }
        }
        Ok(contains_transparency)
    }

    /// True if reading the glyph has no effect and finds no transparency. Then
    /// it can be left for the link to its operators. Documents with bitmap
    /// fonts would otherwise read each glyph once for every text operator.
    fn is_plain(&self, char_proc: &CosObject, context: &mut ValidationContext) -> bool {
        let Some(key) = char_proc.object_key() else {
            return false;
        };
        let path = match context.content.plain_glyphs.get(&key) {
            Some(path) => *path,
            None => {
                let path = painted_path(char_proc, context);
                context.content.plain_glyphs.insert(key, path);
                path
            }
        };
        let is_known = |is_stroke| {
            let paint = self.inherited.paint(is_stroke);
            let options = self.inherited.paint_options(is_stroke);
            is_known_color_space(paint.color_space.as_deref(), options, context)
        };
        path.is_some_and(|path| {
            (!path.fill || is_known(false))
                && (!path.stroke || is_known(true))
                && !context.content.open_streams.contains(&key)
        })
    }

    fn descriptions(&self, context: &mut ValidationContext) -> Result<Rc<GlyphDescriptions>> {
        let char_procs = match self.font.as_type3() {
            Some(font) => font.char_procs()?.unwrap_or_default(),
            None => CosObject::empty(),
        };
        let address = match char_procs.value() {
            CosValue::Dictionary(dictionary) => Arc::as_ptr(dictionary).addr(),
            CosValue::Stream(stream) => Arc::as_ptr(stream).addr(),
            _ => return Ok(Rc::new(GlyphDescriptions::default())),
        };
        if let Some((_, descriptions)) = context.content.glyph_descriptions.get(&address) {
            return Ok(Rc::clone(descriptions));
        }
        let descriptions = Rc::new(GlyphDescriptions::new(&char_procs)?);
        context
            .content
            .glyph_descriptions
            .insert(address, (char_procs, Rc::clone(&descriptions)));
        Ok(descriptions)
    }

    fn stream(
        &self,
        name: &str,
        char_proc: &CosObject,
        context: &mut ValidationContext,
    ) -> Rc<ContentStream> {
        if let Some(stream) = self.streams.borrow().get(name) {
            return Rc::clone(stream);
        }
        let mut handler = Rc::clone(&self.handler);
        if char_proc.known_key("Resources") == Some(true) {
            let resources = char_proc.key("Resources").unwrap_or_default();
            let resources = PdResources::new(resources, &mut context.caches);
            handler = Rc::new(handler.extended_resources(resources, &mut context.caches));
        }
        let stream = Rc::new(ContentStream::new(
            Some(char_proc.clone()),
            handler,
            InheritedState::Fixed(Rc::clone(&self.inherited)),
            StructureElementAccessObject::new(&CosObject::empty()),
        ));
        self.streams
            .borrow_mut()
            .insert(name.to_owned(), Rc::clone(&stream));
        stream
    }
}

impl Default for GlyphDescriptions {
    fn default() -> Self {
        GlyphDescriptions {
            streams: JavaHashMap::new(),
        }
    }
}

impl GlyphDescriptions {
    /// Java ignores the entries of a stream.
    fn new(char_procs: &CosObject) -> Result<Self> {
        if char_procs.cos_type() != CosType::Dictionary {
            return Ok(GlyphDescriptions::default());
        }
        let names = char_procs.key_set().unwrap_or_default();
        let mut streams = JavaHashMap::with_capacity(names.len());
        for name in names {
            let char_proc = char_procs.key(&name).unwrap_or_default();
            if char_proc.is_empty() {
                continue;
            }
            if char_proc.known_key("Resources").is_none() {
                return Err(Error::runtime(
                    "NullPointerException: glyph description is not a stream",
                ));
            }
            streams.insert(name.value(), char_proc);
        }
        Ok(GlyphDescriptions { streams })
    }
}

/// `None` if the glyph needs a resource, sets a color or cannot be read.
fn painted_path(char_proc: &CosObject, context: &mut ValidationContext) -> Option<PaintedPath> {
    let mut path = PaintedPath::default();
    let tokens = read_tokens(char_proc, context).ok()?;
    let mut position = TokenPosition::default();
    while let Some(instruction) = tokens.next_instruction(&mut position) {
        match instruction.operator {
            "f" | "F" | "f*" => path.fill = true,
            "S" | "s" => path.stroke = true,
            "B" | "B*" | "b" | "b*" => {
                path.fill = true;
                path.stroke = true;
            }
            "d0" | "d1" | "q" | "Q" | "cm" | "re" | "m" | "l" | "c" | "v" | "y" | "h" | "n"
            | "W" | "W*" | "w" | "J" | "j" | "M" | "d" | "i" => {}
            _ => return None,
        }
    }
    Some(path)
}
