// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/font/PDFont.java,
// PDSimpleFont.java, PDType0Font.java, PDCIDFont.java, type1/PDType1Font.java,
// truetype/PDTrueTypeFont.java, org/verapdf/factory/fonts/PDFontFactory.java

//! Fonts: widths, Unicode values and glyph names of codes.

mod caches;
mod cid_widths;
mod cmap;
mod descriptor;
mod encoding;
mod program;
mod type3;

pub use caches::FontCaches;
pub use cmap::{CMapFile, CidSystemInfo, PdCMap, SharedCMap};
pub use descriptor::PdFontDescriptor;
pub use encoding::Encoding;
pub use program::SharedProgram;
pub use type3::PdType3Font;

use std::cell::{Cell, OnceCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use vera_font::tables::{
    StandardFont, agl_contains, agl_lookup, standard_font, symbol_set_contains,
    zapf_dingbats_contains,
};
use vera_parser::cos::{CosDictionary, CosObject, CosType, Name};
use vera_parser::parser::CosParser;
use vera_parser::source::{ByteSource, SeekableInput, SourceKind};
use vera_parser::{Error, Result};

use cid_widths::CidWidths;

const DEFAULT_CID_WIDTH: f64 = 1000.0;
/// UTF-16 units of the font name in an ID.
const MAX_ID_NAME_LENGTH: usize = 127;

/// `PDFont`. Clones are the same object, a second [`PdFont::create`] for the
/// same dictionary is not.
#[derive(Debug, Clone)]
pub struct PdFont(Rc<FontData>);

#[derive(Debug)]
struct FontData {
    id: String,
    /// The dictionary of the descendant for a Type 0 font, empty without one.
    dictionary: CosObject,
    descriptor: PdFontDescriptor,
    base_font: Option<String>,
    /// `getSubtypeEntryValue()`
    subtype: Option<Name>,
    kind: FontKind,
    standard_font: Option<&'static StandardFont>,
    program: OnceCell<Option<SharedProgram>>,
    is_successfully_parsed: Cell<bool>,
    encoding: OnceCell<Encoding>,
    to_unicode: OnceCell<PdCMap>,
}

#[derive(Debug)]
enum FontKind {
    Type1,
    TrueType,
    Type3,
    Type0(Type0Data),
    Cid(CidData),
}

#[derive(Debug)]
struct Type0Data {
    dictionary: CosObject,
    encoding: PdCMap,
    cid: CidData,
    /// The CMap from CIDs to Unicode, `None` if there is none.
    unicode_cmap: OnceCell<Option<PdCMap>>,
}

#[derive(Debug)]
struct CidData {
    /// `None` if `Encoding` is neither a stream nor the name of a known CMap.
    cmap: Option<SharedCMap>,
    /// `None` if `W` is not an array.
    widths: OnceCell<Option<CidWidths>>,
}

impl CidData {
    fn new(cmap: Option<SharedCMap>) -> Self {
        CidData {
            cmap,
            widths: OnceCell::new(),
        }
    }

    fn cmap(&self) -> Result<&SharedCMap> {
        self.cmap
            .as_ref()
            .ok_or_else(|| Error::runtime("Type 0 font without CMap"))
    }
}

impl FontData {
    fn new(id: String, dictionary: CosObject, kind: FontKind) -> Self {
        let descriptor = dictionary.key("FontDescriptor").unwrap_or_default();
        FontData {
            id,
            descriptor: PdFontDescriptor::new(descriptor),
            base_font: dictionary.name_key_unicode_value("BaseFont"),
            subtype: dictionary.name_key("Subtype"),
            dictionary,
            kind,
            standard_font: None,
            program: OnceCell::new(),
            is_successfully_parsed: Cell::new(false),
            encoding: OnceCell::new(),
            to_unicode: OnceCell::new(),
        }
    }

    fn cid(&self) -> Option<&CidData> {
        match &self.kind {
            FontKind::Type0(type0) => Some(&type0.cid),
            FontKind::Cid(cid) => Some(cid),
            _ => None,
        }
    }

    fn is_cid(&self) -> bool {
        self.cid().is_some()
    }

    fn cid_cmap(&self) -> Option<&SharedCMap> {
        self.cid()?.cmap.as_ref()
    }

    fn has_subtype(&self, subtype: &str) -> bool {
        self.subtype.as_ref().is_some_and(|name| name == subtype)
    }

    /// `isSubset()`: whether the text before the first `+` that is followed by
    /// something else has six characters.
    fn is_subset(&self) -> Result<bool> {
        let name = self
            .base_font
            .as_deref()
            .ok_or_else(|| Error::runtime("Font without a name"))?;
        // Java drops empty parts at the end
        if !name.is_empty() && name.bytes().all(|byte| byte == b'+') {
            return Err(Error::runtime("Font name without a first part"));
        }
        let prefix = name.split('+').next().unwrap_or_default();
        Ok(prefix.encode_utf16().count() == 6)
    }
}

/// `GFIDGenerator.generateID(PDFont)`
fn font_id(dictionary_id: usize, name: Option<&str>) -> String {
    let name = match name {
        Some(name) if name.len() > MAX_ID_NAME_LENGTH => {
            let units: Vec<u16> = name.encode_utf16().take(MAX_ID_NAME_LENGTH).collect();
            String::from_utf16_lossy(&units)
        }
        name => name.unwrap_or("null").to_owned(),
    };
    format!("{dictionary_id} {name}")
}

impl PdFont {
    pub fn is_same(&self, other: &PdFont) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// `PDFontFactory.getPDFont`: `None` for anything but a font dictionary
    /// with a known subtype. Each call returns a new object.
    pub fn create(dictionary: &CosObject, caches: &mut FontCaches) -> Result<Option<Self>> {
        if dictionary.cos_type() != CosType::Dictionary {
            return Ok(None);
        }
        let dictionary = dictionary.direct_base();
        let subtype = dictionary.name_key("Subtype");
        let kind = match subtype.as_ref().map(Name::as_bytes) {
            Some(b"Type1" | b"MMType1") => FontKind::Type1,
            Some(b"TrueType") => FontKind::TrueType,
            Some(b"Type3") => FontKind::Type3,
            Some(b"Type0") => return Self::new_type0(dictionary, caches).map(Some),
            _ => return Ok(None),
        };
        let name = match kind {
            FontKind::Type3 => dictionary.name_key_string_value("Name"),
            _ => dictionary.name_key_unicode_value("BaseFont"),
        };
        let id = font_id(caches.dictionary_id(&dictionary), name.as_deref());
        let mut font = FontData::new(id, dictionary, kind);
        if matches!(font.kind, FontKind::Type1)
            && font.descriptor.object().size() == Some(0)
            && let Some(standard_font) = font.base_font.as_deref().and_then(standard_font)
        {
            font.descriptor = PdFontDescriptor::for_standard_font(standard_font.is_symbolic());
            font.standard_font = Some(standard_font);
        }
        font.is_successfully_parsed
            .set(matches!(font.kind, FontKind::Type3));
        Ok(Some(PdFont(Rc::new(font))))
    }

    /// A font without `Encoding` is an exception.
    fn new_type0(dictionary: CosObject, caches: &mut FontCaches) -> Result<Self> {
        let descendant = descendant_dictionary(&dictionary);
        let encoding = dictionary.key("Encoding").unwrap_or_default();
        if encoding.is_empty() {
            return Err(Error::runtime(
                "There is no Encoding entry in Type0 font dictionary",
            ));
        }
        let encoding = PdCMap::new(encoding);
        let cmap = encoding.file(caches)?;
        let descendant = descendant.unwrap_or_else(|| CosDictionary::new().into());
        let name = descendant.name_key_unicode_value("BaseFont");
        let id = font_id(caches.dictionary_id(&dictionary), name.as_deref());
        let type0 = Type0Data {
            dictionary,
            encoding,
            cid: CidData::new(cmap),
            unicode_cmap: OnceCell::new(),
        };
        let font = FontData::new(id, descendant, FontKind::Type0(type0));
        Ok(PdFont(Rc::new(font)))
    }

    /// The font below a Type 0 font. It shares the font program.
    pub fn descendant(&self, caches: &mut FontCaches) -> Result<Option<PdFont>> {
        let FontKind::Type0(type0) = &self.0.kind else {
            return Ok(None);
        };
        let Some(dictionary) = descendant_dictionary(&type0.dictionary) else {
            return Ok(None);
        };
        let name = self.0.base_font.as_deref();
        let id = font_id(caches.dictionary_id(&dictionary), name);
        let kind = FontKind::Cid(CidData::new(type0.cid.cmap.clone()));
        let mut font = FontData::new(id, dictionary, kind);
        font.program = OnceCell::from(self.program(caches)?);
        Ok(Some(PdFont(Rc::new(font))))
    }

    /// `GFIDGenerator.generateID(PDFont)`: the same for all fonts made from one
    /// dictionary.
    pub fn id(&self) -> &str {
        &self.0.id
    }

    fn entry(&self, key: &str) -> CosObject {
        self.0.dictionary.key(key).unwrap_or_default()
    }

    /// The dictionary of the font, of the descendant for a Type 0 font.
    pub fn dictionary(&self) -> &CosObject {
        &self.0.dictionary
    }

    pub fn descriptor(&self) -> &PdFontDescriptor {
        &self.0.descriptor
    }

    /// `getName()`: `BaseFont` as UTF-8, `Name` for a Type 3 font.
    pub fn name(&self) -> Option<String> {
        match self.0.kind {
            FontKind::Type3 => self.0.dictionary.name_key_string_value("Name"),
            _ => self.0.base_font.clone(),
        }
    }

    /// `getType()`, empty if it is missing.
    pub fn type_name(&self) -> String {
        self.0
            .dictionary
            .name_key_string_value("Type")
            .unwrap_or_default()
    }

    /// `getSubtype()`
    pub fn subtype(&self) -> Option<Name> {
        match &self.0.kind {
            FontKind::Type0(type0) => type0.dictionary.name_key("Subtype"),
            _ => self.0.subtype.clone(),
        }
    }

    pub fn is_type1(&self) -> bool {
        matches!(self.0.kind, FontKind::Type1)
    }

    pub fn is_true_type(&self) -> bool {
        matches!(self.0.kind, FontKind::TrueType)
    }

    pub fn is_type0(&self) -> bool {
        matches!(self.0.kind, FontKind::Type0(_))
    }

    pub fn as_type3(&self) -> Option<PdType3Font<'_>> {
        matches!(self.0.kind, FontKind::Type3).then_some(PdType3Font(self))
    }

    pub fn is_symbolic(&self) -> bool {
        self.0.descriptor.is_symbolic()
    }

    /// Whether the font is embedded and its program could be read. False until
    /// the font object for this very font has been created.
    pub fn is_successfully_parsed(&self) -> bool {
        self.0.is_successfully_parsed.get()
    }

    pub fn set_successfully_parsed(&self, is_successfully_parsed: bool) {
        self.0.is_successfully_parsed.set(is_successfully_parsed);
    }

    pub fn first_char(&self) -> Option<i64> {
        self.0.dictionary.integer_key("FirstChar")
    }

    pub fn last_char(&self) -> Option<i64> {
        self.0.dictionary.integer_key("LastChar")
    }

    pub fn widths(&self) -> CosObject {
        self.entry("Widths")
    }

    /// The value of `Encoding`.
    pub fn cos_encoding(&self) -> CosObject {
        self.entry("Encoding")
    }

    /// `getEncodingMapping()`
    pub fn encoding(&self) -> &Encoding {
        self.0.encoding.get_or_init(|| {
            let object = self.cos_encoding();
            let encoding = Encoding::new(&object);
            match self.0.standard_font {
                Some(font) if !encoding.has_predefined_names() => {
                    Encoding::for_standard_font(font.encoding_scheme, &object)
                }
                _ => encoding,
            }
        })
    }

    /// `getFontProgram()`: `None` if the font is not embedded or the data
    /// cannot be decoded.
    pub fn program(&self, caches: &mut FontCaches) -> Result<Option<SharedProgram>> {
        if let Some(program) = self.0.program.get() {
            return Ok(program.clone());
        }
        let program = program::load_program(&self.0, caches)?;
        Ok(self.0.program.get_or_init(|| program).clone())
    }

    fn embedded_program(&self, caches: &mut FontCaches) -> Result<SharedProgram> {
        self.program(caches)?
            .ok_or_else(|| Error::runtime("Font program is missing"))
    }

    /// `readCode(InputStream)`: takes one code from the start of `text`. An
    /// I/O error if a Type 0 font has no CMap.
    pub fn read_code(&self, text: &mut &[u8], caches: &FontCaches) -> Result<i32> {
        let budget = caches.memory.budget();
        if let Some(cid) = self.0.cid() {
            let cmap = cid.cmap.as_ref();
            let cmap = cmap.ok_or_else(|| Error::io("No CMap for Type 0 font"))?;
            budget.steps(1 + cmap.code_space_count() as u64)?;
            return cmap.code_from_stream(text);
        }
        budget.steps(1)?;
        Ok(match text.split_first() {
            Some((code, rest)) => {
                *text = rest;
                i32::from(*code)
            }
            None => -1,
        })
    }

    /// `getWidth(int)`: the width in the font dictionary.
    ///
    /// `None` also stands for the metrics of the standard fonts: nobody asks
    /// for them because such a font has no program to compare with.
    pub fn width(&self, code: i32) -> Result<Option<f64>> {
        if let Some(cid) = self.0.cid() {
            return self.cid_width(cid, code).map(Some);
        }
        let known = |key: &str| self.0.dictionary.known_key(key).unwrap_or(false);
        if known("Widths") && known("FirstChar") && known("LastChar") {
            let first = char_bound(self.first_char())?;
            let last = char_bound(self.last_char())?;
            let widths = self.widths().direct_base();
            if let Some(widths) = widths.as_array()
                && !widths.is_empty()
                && (first..=last).contains(&code)
            {
                let index = usize::try_from(code.wrapping_sub(first))
                    .map_err(|_| Error::runtime("Index of a width is negative"))?;
                return Ok(widths.at(index).real());
            }
        }
        let missing_width = self.0.descriptor.missing_width();
        Ok(match self.0.kind {
            FontKind::Type1 | FontKind::Type3 => missing_width,
            _ => Some(missing_width.unwrap_or_default()),
        })
    }

    fn cid_width(&self, cid: &CidData, code: i32) -> Result<f64> {
        let widths = match cid.widths.get() {
            Some(widths) => widths,
            None => {
                let array = self.entry("W").direct_base();
                let widths = array.as_array().map(CidWidths::new).transpose()?;
                cid.widths.get_or_init(|| widths)
            }
        };
        let width = match widths {
            Some(widths) => widths.width(cid.cmap()?.to_cid(code)),
            None => None,
        };
        Ok(width.unwrap_or_else(|| self.default_width()))
    }

    /// `getDefaultWidth()`: `MissingWidth`, or `DW` for a CIDFont.
    pub fn default_width(&self) -> f64 {
        if !self.0.is_cid() {
            return self.0.descriptor.missing_width().unwrap_or_default();
        }
        let width = self.entry("DW");
        match width.cos_type().is_number() {
            true => width.real().unwrap_or(DEFAULT_CID_WIDTH),
            false => DEFAULT_CID_WIDTH,
        }
    }

    /// `getWidthFromProgram(int)`: -1 if the glyph is not found.
    pub fn width_from_program(&self, code: i32, caches: &mut FontCaches) -> Result<f32> {
        if let Some(font) = self.as_type3() {
            return font.width_from_char_proc(code);
        }
        let program = self.embedded_program(caches)?;
        if let Some(cid) = self.0.cid()
            && let Some(type1) = program.as_cff_type1()
        {
            // a CMap addresses the glyphs of such a program by their index
            let gid = cid.cmap()?.to_cid(code);
            if gid != 0 {
                return type1.width_from_gid(gid);
            }
        }
        match self.type1_glyph_name(code) {
            Some(name) => program.glyph_width(name),
            None => program.width(code),
        }
    }

    /// `glyphIsPresent(int)`
    pub fn is_glyph_present(&self, code: i32, caches: &mut FontCaches) -> Result<bool> {
        if let Some(font) = self.as_type3() {
            return font.contains_char_string(code);
        }
        let program = self.embedded_program(caches)?;
        if let Some(cid) = self.0.cid()
            && let Some(type1) = program.as_cff_type1()
        {
            let gid = cid.cmap()?.to_cid(code);
            if gid != 0 {
                return type1.contains_gid(gid);
            }
        }
        match self.type1_glyph_name(code) {
            Some(name) => program.contains_glyph(name),
            None => program.contains_code(code),
        }
    }

    /// Only Type 1 fonts find their glyphs by name.
    fn type1_glyph_name(&self, code: i32) -> Option<&str> {
        self.is_type1().then(|| self.encoding().name(code))?
    }

    fn to_unicode_cmap(&self) -> &PdCMap {
        self.0.to_unicode.get_or_init(|| {
            let dictionary = match &self.0.kind {
                FontKind::Type0(type0) => &type0.dictionary,
                _ => &self.0.dictionary,
            };
            PdCMap::new(dictionary.key("ToUnicode").unwrap_or_default())
        })
    }

    /// `cMapToUnicode(int)`: what `ToUnicode` says.
    pub fn cmap_to_unicode(&self, code: i32, caches: &mut FontCaches) -> Result<Option<String>> {
        let cmap = self.to_unicode_cmap();
        if cmap.is_identity() {
            return Ok(Some(String::from_utf16_lossy(&[code as u16])));
        }
        cmap.to_unicode(code, caches)
    }

    /// `toUnicode(int)`
    pub fn to_unicode(&self, code: i32, caches: &mut FontCaches) -> Result<Option<String>> {
        if let Some(text) = self.cmap_to_unicode(code, caches)? {
            return Ok(Some(text));
        }
        match &self.0.kind {
            FontKind::Type0(type0) => self.cid_to_unicode(type0, code, caches),
            FontKind::Cid(_) => Ok(None),
            _ => {
                let Some(name) = self.glyph_name(code, caches)? else {
                    return Ok(None);
                };
                if let Some(unicode) = agl_lookup(&name) {
                    return Ok(Some(unicode.unicode_string()));
                }
                let is_known = zapf_dingbats_contains(&name) || symbol_set_contains(&name);
                Ok(is_known.then(unchecked_unicode))
            }
        }
    }

    /// `PDType1Font.toUnicodePDFA1(int)`. For PDF/A-1 the value of the other
    /// fonts comes from [`Self::cmap_to_unicode`] or [`Self::to_unicode`].
    pub fn type1_to_unicode_pdfa1(
        &self,
        code: i32,
        caches: &mut FontCaches,
    ) -> Result<Option<String>> {
        if let Some(text) = self.cmap_to_unicode(code, caches)? {
            return Ok(Some(text));
        }
        let name = self.glyph_name(code, caches)?;
        Ok(name
            .filter(|name| agl_contains(name) || symbol_set_contains(name))
            .map(|_| unchecked_unicode()))
    }

    /// From the encoding, else from the font program, even if that is damaged.
    fn glyph_name(&self, code: i32, caches: &mut FontCaches) -> Result<Option<String>> {
        if let Some(name) = self.encoding().name(code) {
            return Ok(Some(name.to_owned()));
        }
        match self.program(caches)? {
            Some(program) => Ok(program.glyph_name(code)?.map(str::to_owned)),
            None => Ok(None),
        }
    }

    /// `isStandard()` of a Type 1 font: not embedded and one of the 14 standard
    /// fonts.
    pub fn is_standard(&self, caches: &mut FontCaches) -> Result<bool> {
        let is_standard = self.is_type1()
            && self
                .0
                .base_font
                .as_deref()
                .is_some_and(|name| standard_font(name).is_some());
        Ok(is_standard && self.program(caches)?.is_none())
    }

    /// `getDescriptorCharSet()`: the names in `CharSet`, none if it is damaged.
    pub fn descriptor_char_set(&self) -> Result<BTreeSet<String>> {
        let Some(char_set) = self.0.descriptor.char_set() else {
            return Ok(BTreeSet::new());
        };
        // `getBytes(ISO_8859_1)`
        let bytes: Arc<[u8]> = char_set
            .chars()
            .map(|c| u8::try_from(c).unwrap_or(b'?'))
            .collect();
        match read_names(ByteSource::new(bytes, SourceKind::Memory)) {
            Err(error) if error.is_io() => Ok(BTreeSet::new()),
            names => names,
        }
    }
}

/// Type 0 fonts and their descendants.
impl PdFont {
    /// `getCMap()`: the value of `Encoding`.
    pub fn cmap(&self) -> Option<&PdCMap> {
        match &self.0.kind {
            FontKind::Type0(type0) => Some(&type0.encoding),
            _ => None,
        }
    }

    /// `toCID(int)`
    pub fn to_cid(&self, code: i32) -> Result<i32> {
        let cid = self.0.cid();
        let cid = cid.ok_or_else(|| Error::runtime("Not a Type 0 font"))?;
        Ok(cid.cmap()?.to_cid(code))
    }

    /// `getCIDSystemInfo()` of the CIDFont.
    pub fn cid_system_info(&self) -> CidSystemInfo {
        CidSystemInfo::new(&self.entry("CIDSystemInfo"))
    }

    pub fn cid_to_gid_map(&self) -> CosObject {
        self.entry("CIDToGIDMap")
    }

    fn cid_to_unicode(
        &self,
        type0: &Type0Data,
        code: i32,
        caches: &mut FontCaches,
    ) -> Result<Option<String>> {
        let encoding_name = type0.encoding.name();
        let is_identity = matches!(encoding_name.as_deref(), Some("Identity-H" | "Identity-V"));
        let unicode_cmap = match type0.unicode_cmap.get() {
            Some(cmap) => cmap,
            None => {
                let name = match is_identity {
                    true => unicode_cmap_of_collection(&self.cid_system_info()),
                    false => Some(unicode_cmap_of_cmap(
                        &type0.encoding.cid_system_info(caches)?.unwrap_or_default(),
                    )),
                };
                let cmap = match name.map(|name| PdCMap::new(Name::from(&*name).into())) {
                    Some(cmap) => cmap.file(caches)?.map(|_| cmap),
                    None => None,
                };
                type0.unicode_cmap.get_or_init(|| cmap)
            }
        };
        let (Some(unicode_cmap), Some(cmap)) = (unicode_cmap, &type0.cid.cmap) else {
            return Ok(None);
        };
        match is_identity {
            true => unicode_cmap.to_unicode(code, caches),
            false => {
                let file = unicode_cmap.file(caches)?;
                Ok(file.and_then(|file| file.to_unicode(cmap.to_cid(code))))
            }
        }
    }
}

/// `setUcsCMapFromIdentity`
fn unicode_cmap_of_collection(info: &CidSystemInfo) -> Option<String> {
    let ordering = info.ordering.as_deref()?;
    let is_known = info.registry.as_deref() == Some("Adobe")
        && ["Japan1", "CNS1", "GB1", "Korea1", "KR"].contains(&ordering);
    is_known.then(|| format!("Adobe-{ordering}-UCS2"))
}

/// `setUcsCMap`
fn unicode_cmap_of_cmap(info: &CidSystemInfo) -> String {
    let text = |value: &Option<String>| value.clone().unwrap_or_else(|| "null".to_owned());
    format!("{}-{}-UCS2", text(&info.registry), text(&info.ordering))
}

/// `getDescendantCOSDictionary`
fn descendant_dictionary(dictionary: &CosObject) -> Option<CosObject> {
    let fonts = dictionary.key("DescendantFonts")?.direct_base();
    let font = fonts.as_array()?.at(0);
    (font.cos_type() == CosType::Dictionary).then(|| font.direct_base())
}

/// A bound that is not a number is an exception.
fn char_bound(value: Option<i64>) -> Result<i32> {
    value
        .map(|value| value as i32)
        .ok_or_else(|| Error::runtime("FirstChar or LastChar is not a number"))
}

/// Tells the rules that the Unicode value does not matter.
fn unchecked_unicode() -> String {
    " ".to_owned()
}

fn read_names(source: ByteSource) -> Result<BTreeSet<String>> {
    let mut parser = CosParser::new(SeekableInput::new(source), &Arc::default());
    let mut names = BTreeSet::new();
    loop {
        let object = parser.next_object()?;
        if object.is_empty() {
            return Ok(names);
        }
        if let Some(name) = object.as_name() {
            names.insert(name.value());
        }
    }
}
