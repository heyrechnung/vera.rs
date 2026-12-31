// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model
// GFGlyph.java, GFCIDGlyph.java, PUAHelper.java, GFIDGenerator.java

use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;

use vera_parser::Result;

use super::{
    FontContext, FontGlyphs, GlyphContent, Links, ModelObject, ModelResult, ProgramKey, Value,
    text_value, unknown_link, unknown_property,
};
use crate::pd::font::{FontCaches, PdFont};
use crate::{Flavour, PdfSpecification};

const NOTDEF: &str = ".notdef";

/// Longest text of a [`GlyphKey`] in a glyph ID, with the separators.
const KEY_LENGTH: usize = 64;

/// The parts of a glyph ID that follow the font.
#[derive(Debug, Clone, Copy)]
pub(super) struct GlyphKey {
    code: i32,
    rendering_mode: i32,
    marked_content: Option<u64>,
    structure_element_hash: i32,
    is_real_content: bool,
}

pub(super) struct Glyph<C> {
    font: PdFont,
    key: GlyphKey,
    data: Rc<GlyphData>,
    /// Of the operator that uses the glyph.
    content: Rc<GlyphContent<C>>,
}

/// What a font says about one code. All uses of the glyph share it.
pub(super) struct GlyphData {
    is_present: Option<bool>,
    width_from_dictionary: Option<f64>,
    width_from_program: Option<f64>,
    name: Option<String>,
    to_unicode: Option<String>,
    /// `None` unless the font is a Type 0 font.
    cid: Option<i32>,
}

/// `GFGlyph.getGlyph`: Java returns the same object for the same key. Here the
/// objects have the same ID, so that only the first one is validated.
pub(super) fn glyph<C: FontContext>(
    font: &PdFont,
    code: i32,
    rendering_mode: i32,
    content: &Rc<GlyphContent<C>>,
    context: &mut C,
) -> Result<Rc<Glyph<C>>> {
    let key = GlyphKey {
        code,
        rendering_mode,
        marked_content: content.marked_content,
        structure_element_hash: content.structure_element_hash,
        is_real_content: content.is_real_content,
    };
    Ok(Rc::new(Glyph {
        font: font.clone(),
        key,
        data: glyph_data(font, code, context)?,
        content: Rc::clone(content),
    }))
}

fn glyph_data<C: FontContext>(font: &PdFont, code: i32, context: &mut C) -> Result<Rc<GlyphData>> {
    let flavour = context.flavour();
    let fonts = context.fonts();
    let program = match font.as_type3() {
        Some(_) => None,
        None => font.program(&mut fonts.caches)?,
    };
    let state = ProgramKey {
        address: program.map(|program| program.address()),
        is_successfully_parsed: font.is_successfully_parsed(),
    };
    let used = fonts.glyphs.entry(font.id().to_owned()).or_default();
    let glyphs = used.0.entry(state).or_insert_with(|| FontGlyphs {
        _font: font.clone(),
        by_code: HashMap::new(),
    });
    if let Some(data) = glyphs.by_code.get(&code) {
        return Ok(Rc::clone(data));
    }
    fonts.caches.memory.add(GLYPH_BYTES)?;
    let data = Rc::new(GlyphData::new(font, code, flavour, &mut fonts.caches)?);
    glyphs.by_code.insert(code, Rc::clone(&data));
    Ok(data)
}

/// Estimated bytes of a glyph in the cache.
const GLYPH_BYTES: usize = 400;

impl GlyphData {
    fn new(font: &PdFont, code: i32, flavour: Flavour, caches: &mut FontCaches) -> Result<Self> {
        let mut glyph = GlyphData {
            is_present: None,
            width_from_dictionary: None,
            width_from_program: None,
            name: None,
            to_unicode: None,
            cid: None,
        };
        let is_type3 = font.as_type3().is_some();
        if is_type3 || font.program(caches)?.is_some() && font.is_successfully_parsed() {
            // every font program has a glyph for code 0
            let is_notdef = code == 0 && !is_type3;
            glyph.is_present = Some(is_notdef || font.is_glyph_present(code, caches)?);
            glyph.width_from_program = Some(match font.width_from_program(code, caches)? {
                -1.0 => font.default_width(),
                width => width.into(),
            });
            glyph.width_from_dictionary = Some(font.width(code)?.unwrap_or_default());
        }
        glyph.name = glyph_name(font, code, caches)?;
        glyph.to_unicode = to_unicode(font, code, flavour, caches)?;
        if font.is_type0() {
            glyph.cid = Some(font.to_cid(code)?);
        }
        Ok(glyph)
    }

    pub(super) fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub(super) fn cid(&self) -> Option<i32> {
        self.cid
    }
}

fn glyph_name(font: &PdFont, code: i32, caches: &mut FontCaches) -> Result<Option<String>> {
    let notdef = || Some(NOTDEF.to_owned());
    if font.is_type0() {
        let Some(program) = font.program(caches)? else {
            return Ok(None);
        };
        if !program.is_successful_parsing() || font.is_glyph_present(code, caches)? {
            return Ok(None);
        }
        return Ok(notdef());
    }
    let is_true_type = font.is_true_type();
    // a symbolic TrueType font ignores its encoding
    if !(is_true_type && font.is_symbolic())
        && let Some(name) = font.encoding().name(code)
    {
        return Ok(Some(name.to_owned()));
    }
    if !is_true_type {
        return Ok(None);
    }
    let Some(program) = font.program(caches)? else {
        return Ok((code == 0).then(notdef).flatten());
    };
    if let Some(name) = program.glyph_name(code)? {
        return Ok(Some(name.to_owned()));
    }
    Ok(match program.contains_code(code)? {
        true => None,
        false => notdef(),
    })
}

/// `None` for the flavours without rules on Unicode values.
fn to_unicode(
    font: &PdFont,
    code: i32,
    flavour: Flavour,
    caches: &mut FontCaches,
) -> Result<Option<String>> {
    if matches!(flavour, Flavour::Pdfa1B | Flavour::Pdfa2B | Flavour::Pdfa3B) {
        return Ok(None);
    }
    if flavour.specification().pdf_specification() == PdfSpecification::PdfReference1_4 {
        if font.as_type3().is_some() {
            return font.cmap_to_unicode(code, caches);
        }
        if font.is_type1() {
            return font.type1_to_unicode_pdfa1(code, caches);
        }
    }
    font.to_unicode(code, caches)
}

/// `PUAHelper.containPUA`
fn contains_private_use_character(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{FFFFD}' | '\u{100000}'..='\u{10FFFD}')
    })
}

impl<C: FontContext> ModelObject<C> for Glyph<C> {
    fn object_type(&self) -> &'static str {
        match self.data.cid {
            Some(_) => "CIDGlyph",
            None => "Glyph",
        }
    }

    fn id(&self) -> Option<String> {
        let GlyphKey {
            code,
            rendering_mode,
            marked_content,
            structure_element_hash,
            is_real_content,
        } = self.key;
        let marked_content = marked_content.map_or_else(String::new, |id| id.to_string());
        let font_id = self.font.id();
        let font_name = self.font.name();
        let font_name = font_name.as_deref().unwrap_or("null");
        // long texts use many glyphs, so avoid growing the string
        let mut id = String::with_capacity(font_id.len() + font_name.len() + KEY_LENGTH);
        write!(
            id,
            "{font_id} {font_name} {code} {rendering_mode} {marked_content} {structure_element_hash} {is_real_content}",
        )
        .ok()?;
        Some(id)
    }

    fn has_local_id(&self) -> bool {
        self.content.is_marked_content_local
    }

    fn property(&self, name: &str, context: &mut C) -> ModelResult<Value> {
        let boolean = |value: Option<bool>| value.map_or(Value::Null, Value::Boolean);
        let real = |value: Option<f64>| value.map_or(Value::Null, Value::Real);
        Ok(match name {
            "name" => text_value(self.data.name.clone()),
            "widthFromDictionary" => real(self.data.width_from_dictionary),
            "widthFromFontProgram" => real(self.data.width_from_program),
            "isGlyphPresent" => boolean(self.data.is_present),
            "toUnicode" => text_value(self.data.to_unicode.clone()),
            "renderingMode" => Value::Integer(self.key.rendering_mode.into()),
            "unicodePUA" => {
                let text = self.data.to_unicode.as_deref();
                Value::Boolean(text.is_some_and(contains_private_use_character))
            }
            "actualTextPresent" => Value::Boolean((self.content.actual_text_present)(context)?),
            _ => return unknown_property(self.object_type_name(), name),
        })
    }

    fn linked_objects(&self, link: &str, _: &mut C) -> Links<C> {
        unknown_link(self.object_type_name(), link)
    }
}

impl<C: FontContext> Glyph<C> {
    fn object_type_name(&self) -> &'static str {
        ModelObject::<C>::object_type(self)
    }
}
