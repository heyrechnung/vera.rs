// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model
// FontFactory.java, GFOpTextShow.java, StaticContainers.java

//! Fonts, font programs, CMaps and glyphs as model objects.

mod cmap;
mod font_object;
mod glyph;
mod program;

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use vera_parser::Error;
use vera_parser::cos::{CosObject, CosString, CosValue};
use vera_parser::limits::Budget;

use super::xmp::FlavourContext;
use super::{ModelError, ModelObject, ModelRef, ModelResult, Value};
use crate::Flavour;
use crate::pd::font::{FontCaches, PdFont};
use font_object::{EmptyFont, FontObject};
use glyph::GlyphData;

/// Validation state that fonts read and change.
pub trait FontContext: FlavourContext + Sized + 'static {
    fn fonts(&mut self) -> &mut FontState<Self>;

    /// A new `CosUnicodeName`.
    fn unicode_name(name: &str) -> ModelRef<Self>;
}

type Links<C> = ModelResult<Vec<Option<ModelRef<C>>>>;

/// The glyphs of all fonts with the same ID.
#[derive(Default)]
struct UsedGlyphs(HashMap<ProgramKey, FontGlyphs>);

/// Where fonts from the same dictionary can differ: only the first one gets a
/// font program, and it is only used after it was parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ProgramKey {
    address: Option<usize>,
    is_successfully_parsed: bool,
}

struct FontGlyphs {
    /// Keeps the address of the program in use.
    _font: PdFont,
    by_code: HashMap<i32, Rc<GlyphData>>,
}

impl UsedGlyphs {
    fn iter(&self) -> impl Iterator<Item = &GlyphData> {
        let fonts = self.0.values();
        fonts.flat_map(|font| font.by_code.values().map(Rc::as_ref))
    }
}

/// What the font objects of a document share.
pub struct FontState<C> {
    /// For [`PdFont`] and [`PdResourcesHandler::font`](crate::pd::resources::PdResourcesHandler::font).
    pub caches: FontCaches,
    /// By the ID of the font and the rendering mode.
    objects: HashMap<(String, i32), ModelRef<C>>,
    /// By the ID of the font.
    glyphs: HashMap<String, UsedGlyphs>,
}

impl<C> FontState<C> {
    pub fn new(flavour: Flavour, budget: &Arc<Budget>) -> Self {
        let specification = flavour.specification().pdf_specification();
        FontState {
            caches: FontCaches::new(specification, budget),
            objects: HashMap::new(),
            glyphs: HashMap::new(),
        }
    }
}

/// Whether `ActualText` applies to a glyph.
pub type ActualTextCheck<C> = Rc<dyn Fn(&mut C) -> ModelResult<bool>>;

/// Where in the content a text operator is. Glyphs that are the same apart
/// from [`actual_text_present`](Self::actual_text_present) are one object.
pub struct GlyphContent<C> {
    /// Identity of the property dictionary, 0 for marked content without one,
    /// `None` outside of marked content.
    pub marked_content: Option<u64>,
    /// True if the property dictionary belongs to a single operator of the
    /// content, so that no other content stream refers to it.
    pub is_marked_content_local: bool,
    /// `StructureElementAccessObject.hashCode()`
    pub structure_element_hash: i32,
    pub is_real_content: bool,
    pub actual_text_present: ActualTextCheck<C>,
}

/// The `charStrings` of a Type 3 font.
pub type CharStrings<C> = Rc<dyn Fn(&mut C) -> Links<C>>;

/// `FontFactory.parseFont` for all fonts but Type 3. Fonts made from the same
/// dictionary share one object, but only the first one gets a font program.
pub fn font_object<C: FontContext>(
    font: Option<&PdFont>,
    rendering_mode: i32,
    context: &mut C,
) -> ModelResult<ModelRef<C>> {
    let Some(font) = font else {
        return Ok(Rc::new(EmptyFont));
    };
    let key = (font.id().to_owned(), rendering_mode);
    if let Some(object) = context.fonts().objects.get(&key) {
        return Ok(object.clone());
    }
    let object: ModelRef<C> = Rc::new(FontObject::new(font, rendering_mode, context)?);
    context.fonts().objects.insert(key, object.clone());
    Ok(object)
}

/// `new GFPDType3Font(..)`. The object is not cached.
pub fn type3_font_object<C: FontContext>(
    font: &PdFont,
    rendering_mode: i32,
    char_strings: CharStrings<C>,
) -> ModelRef<C> {
    Rc::new(FontObject::new_type3(font, rendering_mode, char_strings))
}

/// `getUsedGlyphs()`: a glyph for each code in `operand`, the first operand of
/// a text operator. A string ends where a code cannot be read.
pub fn used_glyphs<C: FontContext>(
    font: &PdFont,
    operand: Option<&CosObject>,
    rendering_mode: i32,
    content: &Rc<GlyphContent<C>>,
    context: &mut C,
) -> ModelResult<Vec<ModelRef<C>>> {
    let mut glyphs: Vec<ModelRef<C>> = Vec::new();
    let Some(operand) = operand.map(CosObject::direct_base) else {
        return Ok(glyphs);
    };
    let items = match operand.as_array() {
        Some(array) => array.items(),
        None => std::slice::from_ref(&operand),
    };
    for item in items {
        let item = item.direct_base();
        let CosValue::String(string) = item.value() else {
            continue;
        };
        let mut text = CosString::as_bytes(string);
        while !text.is_empty() {
            match font.read_code(&mut text, &context.fonts().caches) {
                Ok(code) => {
                    glyphs.push(glyph::glyph(font, code, rendering_mode, content, context)?);
                }
                Err(error) if error.is_io() => break,
                Err(error) => return Err(error.into()),
            }
        }
    }
    Ok(glyphs)
}

fn text_value(text: Option<String>) -> Value {
    text.map_or(Value::Null, |text| Value::String(text.into()))
}

fn integer_value(value: Option<i64>) -> Value {
    value.map_or(Value::Null, Value::Integer)
}

fn unknown_property<T>(object_type: &str, name: &str) -> ModelResult<T> {
    Err(ModelError::Failed(Error::runtime(format!(
        "{object_type} has no property {name}"
    ))))
}

fn unknown_link<T>(object_type: &str, link: &str) -> ModelResult<T> {
    Err(ModelError::Failed(Error::runtime(format!(
        "{object_type} has no link {link}"
    ))))
}
