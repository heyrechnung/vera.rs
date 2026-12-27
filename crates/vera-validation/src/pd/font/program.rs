// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/tools/FontProgramIDGenerator.java,
// PDType1Font.java, PDTrueTypeFont.java, PDCIDFont.java, PDFont.java

use std::cell::Cell;
use std::ops::Deref;
use std::rc::Rc;

use vera_font::cff::CffFontProgram;
use vera_font::opentype::{OpenTypeFontProgram, OpenTypeKind};
use vera_font::program::FontProgram;
use vera_font::truetype::{
    CidFontType2Program, CidToGidMapping, TrueTypeEncoding, TrueTypeFontProgram,
};
use vera_font::type1::Type1FontProgram;
use vera_parser::cos::{CosKey, CosObject, CosType, CosValue, FilterFlags};
use vera_parser::limits::Memory;
use vera_parser::source::ByteSource;
use vera_parser::stream::ByteStream;
use vera_parser::{Error, Result};

use super::cmap::SharedCMap;
use super::encoding::differences;
use super::{FontCaches, FontData, FontKind};

/// A font program in the cache. All fonts with the same key use what the first
/// one of them has parsed.
#[derive(Debug, Clone)]
pub struct SharedProgram(Rc<ProgramState>);

#[derive(Debug)]
struct ProgramState {
    program: Box<dyn FontProgram>,
    is_parsed: Cell<bool>,
}

impl SharedProgram {
    pub fn address(&self) -> usize {
        Rc::as_ptr(&self.0).addr()
    }

    fn new(program: impl FontProgram + 'static) -> Self {
        SharedProgram(Rc::new(ProgramState {
            program: Box::new(program),
            is_parsed: Cell::new(false),
        }))
    }

    /// `parseFont()` when a font object is created: true if the program can be
    /// used. Only the first font learns about an exception.
    pub fn parse(&self) -> Result<bool> {
        if !self.0.is_parsed.replace(true)
            && let Some(error) = self.0.program.parse_error()
        {
            return match error.is_io() {
                true => Ok(false),
                false => Err(error.clone()),
            };
        }
        Ok(self.is_successful_parsing())
    }

    /// False before [`Self::parse`].
    pub fn is_successful_parsing(&self) -> bool {
        self.0.is_parsed.get() && self.0.program.is_successful_parsing()
    }
}

impl Deref for SharedProgram {
    type Target = dyn FontProgram;

    fn deref(&self) -> &Self::Target {
        &*self.0.program
    }
}

/// Object key of a dictionary entry. All direct and missing entries are the
/// same, although their content may differ.
type EntryKey = Option<CosKey>;

/// `FontProgramIDGenerator`
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum ProgramKey {
    Type1(CosKey),
    Cff {
        key: CosKey,
        cmap: Option<u64>,
        is_subset: bool,
    },
    TrueType {
        key: CosKey,
        is_symbolic: bool,
        encoding: EntryKey,
    },
    OpenType {
        key: CosKey,
        cmap: Option<u64>,
        is_cff: bool,
        is_symbolic: bool,
        encoding: EntryKey,
        is_subset: bool,
    },
    CidFontType2 {
        key: CosKey,
        cmap: Option<u64>,
        cid_to_gid: EntryKey,
    },
}

/// Estimated bytes of a font program without glyphs.
const PROGRAM_BYTES: usize = 2000;

/// Estimated size of the tables read from a font file, compared to the file.
const TABLES_FACTOR: usize = 4;

/// `getFontProgram()` of a font that has not looked for its program yet.
pub(super) fn load_program(
    font: &FontData,
    caches: &mut FontCaches,
) -> Result<Option<SharedProgram>> {
    match &font.kind {
        FontKind::Type1 => ignore_exceptions(load_type1(font, caches)),
        FontKind::TrueType => ignore_exceptions(load_true_type(font, caches)),
        FontKind::Type3 => Ok(None),
        FontKind::Type0(_) | FontKind::Cid(_) => load_cid(font, caches),
    }
}

/// `catch (Exception e)`: the font counts as not embedded.
fn ignore_exceptions(program: Result<Option<SharedProgram>>) -> Result<Option<SharedProgram>> {
    match program {
        Err(Error::Limit(limit)) => Err(Error::Limit(limit)),
        program => Ok(program.unwrap_or(None)),
    }
}

fn load_type1(font: &FontData, caches: &mut FontCaches) -> Result<Option<SharedProgram>> {
    if let Some(stream) = font.descriptor.font_file("FontFile") {
        let key = ProgramKey::Type1(stream_key(&stream)?);
        return caches.program(key, |memory| {
            Ok(SharedProgram::new(Type1FontProgram::parse(
                open(&stream)?,
                memory.budget(),
            )?))
        });
    }
    let Some(stream) = font.descriptor.font_file("FontFile3") else {
        return Ok(None);
    };
    let subtype = stream.name_key("Subtype");
    let is_subset = font.is_subset()?;
    match subtype.as_ref().map(|subtype| subtype.as_bytes()) {
        Some(b"Type1C") => load_cff(&stream, None, is_subset, caches),
        Some(b"OpenType") => load_open_type(font, &stream, None, is_subset, caches),
        _ => Ok(None),
    }
}

fn load_true_type(font: &FontData, caches: &mut FontCaches) -> Result<Option<SharedProgram>> {
    if let Some(stream) = font.descriptor.font_file("FontFile2") {
        let encoding = entry(&font.dictionary, "Encoding");
        let is_symbolic = font.descriptor.is_symbolic();
        let key = ProgramKey::TrueType {
            key: stream_key(&stream)?,
            is_symbolic,
            encoding: encoding.object_key(),
        };
        return caches.program(key, |memory| {
            let source = read(open(&stream)?, memory)?;
            let encoding = true_type_encoding(&encoding);
            let program = TrueTypeFontProgram::parse(source, is_symbolic, encoding);
            Ok(SharedProgram::new(program))
        });
    }
    match font.descriptor.font_file("FontFile3") {
        Some(stream) => {
            let is_subset = font.is_subset()?;
            load_open_type(font, &stream, None, is_subset, caches)
        }
        None => Ok(None),
    }
}

/// Unlike the other fonts a CIDFont passes on some runtime errors.
fn load_cid(font: &FontData, caches: &mut FontCaches) -> Result<Option<SharedProgram>> {
    let cmap = font.cid_cmap();
    if font.has_subtype("CIDFontType2")
        && let Some(stream) = font.descriptor.font_file("FontFile2")
    {
        return match load_cid_font_type2(font, &stream, cmap, caches) {
            Err(error) if error.is_io() => Ok(None),
            program => program,
        };
    }
    let Some(stream) = font.descriptor.font_file("FontFile3") else {
        return Ok(None);
    };
    let subtype = entry(&stream, "Subtype").direct_base();
    let subtype = match subtype.value() {
        CosValue::Empty => None,
        CosValue::Name(name) => Some(name.as_bytes()),
        _ => return Err(Error::runtime("Subtype of a font file is not a name")),
    };
    ignore_exceptions(font.is_subset().and_then(|is_subset| match subtype {
        Some(b"CIDFontType0C") => load_cff(&stream, cmap, is_subset, caches),
        Some(b"OpenType") => load_open_type(font, &stream, cmap, is_subset, caches),
        _ => Ok(None),
    }))
}

fn load_cff(
    stream: &CosObject,
    cmap: Option<&SharedCMap>,
    is_subset: bool,
    caches: &mut FontCaches,
) -> Result<Option<SharedProgram>> {
    let key = ProgramKey::Cff {
        key: stream_key(stream)?,
        cmap: cmap.map(SharedCMap::id),
        is_subset,
    };
    caches.program(key, |memory| {
        let source = read(open(stream)?, memory)?;
        let cmap = cmap.map(SharedCMap::cid_mapping);
        Ok(SharedProgram::new(CffFontProgram::parse(
            source, cmap, is_subset,
        )))
    })
}

fn load_cid_font_type2(
    font: &FontData,
    stream: &CosObject,
    cmap: Option<&SharedCMap>,
    caches: &mut FontCaches,
) -> Result<Option<SharedProgram>> {
    let cid_to_gid = entry(&font.dictionary, "CIDToGIDMap");
    let key = ProgramKey::CidFontType2 {
        key: stream_key(stream)?,
        cmap: cmap.map(SharedCMap::id),
        cid_to_gid: cid_to_gid.object_key(),
    };
    caches.program(key, |memory| {
        let source = read(open(stream)?, memory)?;
        let cmap = cmap.map(SharedCMap::cid_mapping);
        let cid_to_gid = cid_to_gid_mapping(&cid_to_gid, memory)?;
        Ok(SharedProgram::new(CidFontType2Program::parse(
            source, cmap, cid_to_gid,
        )))
    })
}

fn load_open_type(
    font: &FontData,
    stream: &CosObject,
    cmap: Option<&SharedCMap>,
    is_subset: bool,
    caches: &mut FontCaches,
) -> Result<Option<SharedProgram>> {
    let encoding = entry(&font.dictionary, "Encoding");
    let is_symbolic = font.descriptor.is_symbolic();
    let is_cid_font_type2 = font.is_cid() && font.has_subtype("CIDFontType2");
    let is_cff = match &font.kind {
        FontKind::TrueType => false,
        FontKind::Type1 => true,
        _ => !is_cid_font_type2 && !font.has_subtype("TrueType"),
    };
    let key = ProgramKey::OpenType {
        key: stream_key(stream)?,
        cmap: cmap.map(SharedCMap::id),
        is_cff,
        is_symbolic,
        encoding: encoding.object_key(),
        is_subset,
    };
    caches.program(key, |memory| {
        let data = open(stream)?;
        let cmap = cmap.map(SharedCMap::cid_mapping);
        let kind = if is_cid_font_type2 {
            OpenTypeKind::CidFontType2 {
                cmap,
                cid_to_gid: cid_to_gid_mapping(&entry(&font.dictionary, "CIDToGIDMap"), memory),
            }
        } else if is_cff {
            OpenTypeKind::Cff { cmap, is_subset }
        } else {
            OpenTypeKind::TrueType {
                is_symbolic,
                encoding: true_type_encoding(&encoding),
            }
        };
        Ok(SharedProgram::new(OpenTypeFontProgram::parse(
            read(data, memory),
            kind,
        )))
    })
}

impl FontCaches {
    /// A program that cannot be created is not cached.
    fn program(
        &mut self,
        key: ProgramKey,
        create: impl FnOnce(&Memory) -> Result<SharedProgram>,
    ) -> Result<Option<SharedProgram>> {
        if let Some(program) = self.programs.get(&key) {
            return Ok(Some(program.clone()));
        }
        self.memory.add(PROGRAM_BYTES)?;
        let program = create(&self.memory)?;
        self.programs.insert(key, program.clone());
        Ok(Some(program))
    }
}

fn entry(dictionary: &CosObject, key: &str) -> CosObject {
    dictionary.key(key).unwrap_or_default()
}

fn stream_key(stream: &CosObject) -> Result<CosKey> {
    stream
        .object_key()
        .ok_or_else(|| Error::runtime("Font file without object key"))
}

fn open(stream: &CosObject) -> Result<Box<dyn ByteStream>> {
    stream
        .data(FilterFlags::Decode)?
        .ok_or_else(|| Error::runtime("Font file is not a stream"))
}

fn read(mut data: Box<dyn ByteStream>, memory: &Memory) -> Result<ByteSource> {
    let source = ByteSource::from_stream(&mut *data, memory.budget())?;
    memory.add(TABLES_FACTOR * source.len())?;
    Ok(source)
}

fn true_type_encoding(encoding: &CosObject) -> TrueTypeEncoding {
    match encoding.cos_type() {
        CosType::Undefined => TrueTypeEncoding::Absent,
        CosType::Name => TrueTypeEncoding::Name(encoding.string().unwrap_or_default()),
        CosType::Dictionary => TrueTypeEncoding::Dictionary {
            base_encoding: encoding.name_key_string_value("BaseEncoding"),
            differences: differences(encoding),
        },
        _ => TrueTypeEncoding::Invalid,
    }
}

/// `new CIDToGIDMapping(COSObject)`
fn cid_to_gid_mapping(mapping: &CosObject, memory: &Memory) -> Result<CidToGidMapping> {
    match mapping.data(FilterFlags::Decode)? {
        Some(mut data) => CidToGidMapping::from_stream(&mut *data, memory),
        None => Ok(CidToGidMapping::Identity),
    }
}
