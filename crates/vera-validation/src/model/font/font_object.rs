// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model
// GFPDFont.java, GFPDSimpleFont.java, GFPDType1Font.java, GFPDTrueTypeFont.java,
// GFPDType3Font.java, GFPDType0Font.java, GFPDCIDFont.java, GFPDEmptyFont.java

use std::rc::Rc;

use vera_font::tables::agl_contains;
use vera_parser::cos::{CosType, FilterFlags, Name};
use vera_parser::stream::ByteStream;
use vera_parser::{Error, Result};

use super::cmap::CMapObject;
use super::program::{FontProgramObject, TrueTypeProgramObject};
use super::{
    CharStrings, FontContext, Links, ModelObject, ModelRef, ModelResult, Value, integer_value,
    text_value, unknown_link, unknown_property,
};
use crate::Specification;
use crate::pd::font::{CidSystemInfo, FontCaches, PdFont};

const NOTDEF: &str = ".notdef";
const MAX_CID_SET_SIZE: usize = 16384;
const CID_SET_READ_SIZE: usize = 2048;
const EMPTY_FONT_TYPE: &str = "PDResource";

/// Stands for a font that is not in the resources.
pub(super) struct EmptyFont;

impl<C: FontContext> ModelObject<C> for EmptyFont {
    fn object_type(&self) -> &'static str {
        EMPTY_FONT_TYPE
    }

    fn property(&self, name: &str, _: &mut C) -> ModelResult<Value> {
        unknown_property(EMPTY_FONT_TYPE, name)
    }

    fn linked_objects(&self, link: &str, _: &mut C) -> Links<C> {
        unknown_link(EMPTY_FONT_TYPE, link)
    }
}

pub(super) struct FontObject<C> {
    font: PdFont,
    rendering_mode: i32,
    is_program_parsed: bool,
    kind: FontKind<C>,
}

enum FontKind<C> {
    Type1,
    TrueType,
    Type3(CharStrings<C>),
    Type0 {
        descendant: Option<Rc<FontObject<C>>>,
    },
    /// With the ID of the Type 0 font, which the glyphs belong to.
    Cid {
        type0_id: String,
    },
}

impl<C: FontContext> FontObject<C> {
    /// Tells `font` whether its program can be used.
    pub fn new(font: &PdFont, rendering_mode: i32, context: &mut C) -> Result<Self> {
        let caches = &mut context.fonts().caches;
        if !font.is_type0() {
            let kind = match font.is_type1() {
                true => FontKind::Type1,
                false => FontKind::TrueType,
            };
            return Self::with_program(font.clone(), rendering_mode, kind, caches);
        }
        let descendant = match font.descendant(caches)? {
            Some(descendant) => {
                let type0_id = font.id().to_owned();
                let kind = FontKind::Cid { type0_id };
                let object = Self::with_program(descendant, rendering_mode, kind, caches)?;
                Some(Rc::new(object))
            }
            None => None,
        };
        let is_program_parsed = descendant
            .as_ref()
            .is_some_and(|descendant| descendant.is_program_parsed);
        font.set_successfully_parsed(is_program_parsed);
        Ok(FontObject {
            font: font.clone(),
            rendering_mode,
            is_program_parsed,
            kind: FontKind::Type0 { descendant },
        })
    }

    pub fn new_type3(font: &PdFont, rendering_mode: i32, char_strings: CharStrings<C>) -> Self {
        FontObject {
            font: font.clone(),
            rendering_mode,
            is_program_parsed: false,
            kind: FontKind::Type3(char_strings),
        }
    }

    fn with_program(
        font: PdFont,
        rendering_mode: i32,
        kind: FontKind<C>,
        caches: &mut FontCaches,
    ) -> Result<Self> {
        let is_program_parsed = match font.program(caches)? {
            Some(program) => program.parse()?,
            None => false,
        };
        font.set_successfully_parsed(is_program_parsed);
        Ok(FontObject {
            font,
            rendering_mode,
            is_program_parsed,
            kind,
        })
    }

    fn type_name(&self) -> &'static str {
        match self.kind {
            FontKind::Type1 => "PDType1Font",
            FontKind::TrueType => "PDTrueTypeFont",
            FontKind::Type3(_) => "PDType3Font",
            FontKind::Type0 { .. } => "PDType0Font",
            FontKind::Cid { .. } => "PDCIDFont",
        }
    }

    fn font_file(&self, caches: &mut FontCaches) -> Result<Option<ModelRef<C>>> {
        let Some(program) = self.font.program(caches)? else {
            return Ok(None);
        };
        if !self.is_program_parsed {
            return Ok(None);
        }
        let subtype = self.font.subtype();
        if subtype
            .as_ref()
            .is_some_and(|subtype| subtype == "TrueType")
        {
            return Ok(Some(Rc::new(TrueTypeProgramObject::new(program)?)));
        }
        let owner = match &self.kind {
            FontKind::Type0 { descendant } => descendant.as_deref(),
            _ if subtype.is_some_and(|subtype| subtype == "Type0") => None,
            _ => Some(self),
        };
        let owner = owner.ok_or_else(|| Error::runtime("Type 0 font without descendant"))?;
        Ok(Some(Rc::new(FontProgramObject::new(owner.font.id()))))
    }

    fn font_property(&self, name: &str, caches: &mut FontCaches) -> ModelResult<Value> {
        let font = &self.font;
        let name_value = |name: Option<Name>| text_value(name.map(|name| name.value()));
        Ok(match name {
            "Type" => text_value(Some(font.type_name())),
            "Subtype" => name_value(font.subtype()),
            "fontName" => text_value(font.name()),
            "isSymbolic" => Value::Boolean(font.is_symbolic()),
            "renderingMode" => Value::Integer(self.rendering_mode.into()),
            "fontFileSubtype" => name_value(font.descriptor().font_file_subtype()),
            "containsFontFile" => {
                Value::Boolean(self.is_program_parsed && font.program(caches)?.is_some())
            }
            _ => return unknown_property(self.type_name(), name),
        })
    }

    fn simple_font_property(&self, name: &str, caches: &mut FontCaches) -> ModelResult<Value> {
        let font = &self.font;
        Ok(match name {
            "isStandard" => Value::Boolean(font.is_standard(caches)?),
            "FirstChar" => integer_value(font.first_char()),
            "LastChar" => integer_value(font.last_char()),
            "Widths_size" => {
                let widths = font.widths().direct_base();
                integer_value(widths.as_array().map(|widths| widths.len() as i64))
            }
            "Encoding" => text_value(encoding_name(font)?),
            "containsDifferences" => {
                let encoding = font.cos_encoding();
                Value::Boolean(
                    encoding.cos_type() == CosType::Dictionary
                        && encoding.known_key("Differences") == Some(true),
                )
            }
            _ => return self.font_property(name, caches),
        })
    }

    fn type0_property(&self, name: &str, caches: &mut FontCaches) -> ModelResult<Value> {
        let font = &self.font;
        let cmap = |caches: &FontCaches| -> Result<CidSystemInfo> {
            let info = match font.cmap() {
                Some(cmap) => cmap.cid_system_info(caches)?,
                None => None,
            };
            Ok(info.unwrap_or_default())
        };
        let supplement = |info: CidSystemInfo| Value::Integer(info.supplement.unwrap_or(0));
        Ok(match name {
            "CIDFontOrdering" => text_value(font.cid_system_info().ordering),
            "CMapOrdering" => text_value(cmap(caches)?.ordering),
            "CIDFontRegistry" => text_value(font.cid_system_info().registry),
            "CMapRegistry" => text_value(cmap(caches)?.registry),
            "CIDFontSupplement" => supplement(font.cid_system_info()),
            "CMapSupplement" => supplement(cmap(caches)?),
            "cmapName" => text_value(font.cmap().and_then(|cmap| cmap.name())),
            _ => return self.font_property(name, caches),
        })
    }

    /// `getcharSetListsAllGlyphs()`: PDF/A-1 only checks the glyphs that have
    /// been used so far.
    fn char_set_lists_all_glyphs(&self, context: &mut C) -> Result<bool> {
        if !self.is_program_parsed {
            return Ok(false);
        }
        let listed = self.font.descriptor_char_set()?;
        let program = self.font.program(&mut context.fonts().caches)?;
        let program = program.ok_or_else(|| Error::runtime("Font program is missing"))?;
        let present = program.char_set()?;
        if context.flavour().specification() == Specification::Iso19005_1 {
            let glyphs = context.fonts().glyphs.get(self.font.id());
            return Ok(glyphs.is_none_or(|glyphs| {
                glyphs
                    .iter()
                    .filter_map(|glyph| glyph.name())
                    .all(|name| !present.contains(name) || listed.contains(name))
            }));
        }
        if listed.len() != present.len() && listed.len() + 1 != present.len() {
            return Ok(false);
        }
        let listed_exist = listed
            .iter()
            .all(|name| name == NOTDEF || present.contains(name.as_str()));
        let present_are_listed = present
            .iter()
            .all(|&name| name == NOTDEF || listed.contains(name));
        Ok(listed_exist && present_are_listed)
    }

    /// `getcidSetListsAllGlyphs()`: PDF/A-1 only checks the glyphs that have
    /// been used so far.
    fn cid_set_lists_all_glyphs(&self, type0_id: &str, context: &mut C) -> Result<bool> {
        if !self.is_program_parsed {
            return Ok(false);
        }
        let Some(stream) = self.font.descriptor().cid_set() else {
            return Ok(true);
        };
        let cid_set = match stream.data(FilterFlags::Decode) {
            Ok(Some(mut data)) => CidSet::read(&mut *data),
            Ok(None) => return Ok(true),
            Err(error) => Err(error),
        };
        let cid_set = match cid_set {
            Err(error) if error.is_io() => return Ok(false),
            cid_set => cid_set?,
        };
        let program = self.font.program(&mut context.fonts().caches)?;
        let program = program.ok_or_else(|| Error::runtime("Font program is missing"))?;
        if context.flavour().specification() == Specification::Iso19005_1 {
            let glyphs = context.fonts().glyphs.get(type0_id);
            for glyph in glyphs.iter().flat_map(|glyphs| glyphs.iter()) {
                let Some(cid) = glyph.cid() else { continue };
                if cid != 0 && program.contains_cid(cid)? && !cid_set.contains(cid)? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        for cid in program.cid_list()? {
            if cid != 0 && !cid_set.contains(cid)? {
                return Ok(false);
            }
        }
        for cid in cid_set.cids() {
            if cid != 0 && !program.contains_cid(cid)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// The name of `Encoding` or its `BaseEncoding`. Anything but a name and a
/// dictionary is an exception.
fn encoding_name(font: &PdFont) -> Result<Option<String>> {
    let encoding = font.cos_encoding();
    if encoding.is_empty() {
        return Ok(None);
    }
    if encoding.cos_type() == CosType::Name {
        return Ok(encoding.string());
    }
    let base_encoding = encoding.key("BaseEncoding");
    let base_encoding =
        base_encoding.ok_or_else(|| Error::runtime("Encoding is not a dictionary"))?;
    Ok(base_encoding.string())
}

/// `getdifferencesAreUnicodeCompliant()`
fn differences_are_unicode_compliant(
    font: &PdFont,
    is_program_parsed: bool,
    caches: &mut FontCaches,
) -> Result<bool> {
    let Some(program) = font.program(caches)? else {
        return Ok(true);
    };
    if !is_program_parsed {
        return Ok(false);
    }
    let program = program
        .as_true_type()
        .ok_or_else(|| Error::runtime("Not a TrueType font program"))?;
    if !program.is_cmap_present(3, 1) {
        return Ok(false);
    }
    let encoding = font.cos_encoding();
    if encoding.is_empty() || encoding.cos_type() == CosType::Name {
        return Ok(true);
    }
    let differences = encoding
        .key("Differences")
        .ok_or_else(|| Error::runtime("Encoding is not a dictionary"))?
        .direct_base();
    let items = differences
        .as_array()
        .map_or(&[][..], |array| array.items());
    Ok(items
        .iter()
        .filter_map(|item| item.name())
        .all(|name| agl_contains(&name.value())))
}

/// The bits of a `CIDSet` stream, the highest bit of a byte first.
struct CidSet(Vec<u8>);

impl CidSet {
    /// `getCIDsFromCIDSet`: a read that does not fill the buffer counts as the
    /// end of the stream, everything behind 16384 bytes is left out.
    fn read(data: &mut dyn ByteStream) -> Result<Self> {
        let mut bytes = Vec::new();
        let mut buffer = [0; CID_SET_READ_SIZE];
        while let Some(count) = data.read(&mut buffer)? {
            bytes.extend_from_slice(&buffer[..count]);
            if count < CID_SET_READ_SIZE || bytes.len() >= MAX_CID_SET_SIZE {
                break;
            }
        }
        bytes.truncate(MAX_CID_SET_SIZE);
        Ok(CidSet(bytes))
    }

    /// `BitSet.get(int)`
    fn contains(&self, cid: i32) -> Result<bool> {
        let cid = usize::try_from(cid).map_err(|_| Error::runtime("CID is negative"))?;
        let byte = self.0.get(cid / 8).copied().unwrap_or(0);
        Ok(byte & (0x80 >> (cid % 8)) != 0)
    }

    fn cids(&self) -> impl Iterator<Item = i32> {
        self.0.iter().zip(0..).flat_map(|(&byte, index)| {
            (0..8)
                .filter(move |bit| byte & (0x80 >> bit) != 0)
                .map(move |bit| index * 8 + bit)
        })
    }
}

impl<C: FontContext> ModelObject<C> for FontObject<C> {
    fn object_type(&self) -> &'static str {
        self.type_name()
    }

    fn id(&self) -> Option<String> {
        Some(self.font.id().to_owned())
    }

    fn property(&self, name: &str, context: &mut C) -> ModelResult<Value> {
        let font = &self.font;
        match (&self.kind, name) {
            (FontKind::Type1, "CharSet") => Ok(text_value(font.descriptor().char_set())),
            (FontKind::Type1, "charSetListsAllGlyphs") => {
                Ok(Value::Boolean(self.char_set_lists_all_glyphs(context)?))
            }
            (FontKind::TrueType, "differencesAreUnicodeCompliant") => {
                let caches = &mut context.fonts().caches;
                Ok(Value::Boolean(differences_are_unicode_compliant(
                    font,
                    self.is_program_parsed,
                    caches,
                )?))
            }
            (FontKind::Cid { .. }, "CIDToGIDMap") => {
                let mapping = font.cid_to_gid_map();
                let is_identity = mapping.name().is_some_and(|name| name == "Identity");
                Ok(match mapping.cos_type() {
                    CosType::Stream => Value::String("Custom".into()),
                    _ if is_identity => Value::String("Identity".into()),
                    _ => Value::Null,
                })
            }
            (FontKind::Cid { .. }, "containsCIDSet") => {
                Ok(Value::Boolean(font.descriptor().cid_set().is_some()))
            }
            (FontKind::Cid { type0_id }, "cidSetListsAllGlyphs") => Ok(Value::Boolean(
                self.cid_set_lists_all_glyphs(type0_id, context)?,
            )),
            (FontKind::Type0 { .. }, _) => self.type0_property(name, &mut context.fonts().caches),
            (FontKind::Cid { .. }, _) => self.font_property(name, &mut context.fonts().caches),
            _ => self.simple_font_property(name, &mut context.fonts().caches),
        }
    }

    fn linked_objects(&self, link: &str, context: &mut C) -> Links<C> {
        let object = match (&self.kind, link) {
            (_, "fontFile") => self.font_file(&mut context.fonts().caches)?,
            (_, "BaseFont") => self.font.name().map(|name| C::unicode_name(&name)),
            (FontKind::Type3(char_strings), "charStrings") => return char_strings(context),
            (FontKind::Type0 { descendant }, "DescendantFonts") => descendant
                .as_ref()
                .map(|descendant| descendant.clone() as ModelRef<C>),
            (FontKind::Type0 { .. }, "Encoding") => {
                let cmap = self.font.cmap();
                cmap.map(|cmap| Rc::new(CMapObject::new(cmap)) as ModelRef<C>)
            }
            _ => return unknown_link(self.type_name(), link),
        };
        Ok(object.map(Some).into_iter().collect())
    }
}
