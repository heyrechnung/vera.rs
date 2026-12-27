// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: OpenTypeFontProgram.java

use std::collections::BTreeSet;
use std::sync::Arc;

use vera_parser::source::ByteSource;
use vera_parser::{Error, Result};

use crate::cff::{CffFontProgram, CffType1FontProgram};
use crate::input::{FontInput, Parsed};
use crate::program::{CidMapping, FontProgram, not_parsed};
use crate::truetype::{
    CidFontType2Program, CidToGidMapping, TrueTypeEncoding, TrueTypeFontProgram,
};

const CFF: u32 = u32::from_be_bytes(*b"CFF ");

/// Which font uses the program decides how it is read, the program itself
/// does not.
#[derive(Debug)]
pub enum OpenTypeKind {
    Cff {
        cmap: Option<Arc<dyn CidMapping>>,
        is_subset: bool,
    },
    CidFontType2 {
        cmap: Option<Arc<dyn CidMapping>>,
        cid_to_gid: Result<CidToGidMapping>,
    },
    TrueType {
        is_symbolic: bool,
        encoding: TrueTypeEncoding,
    },
}

#[derive(Debug)]
pub struct OpenTypeFontProgram {
    font: Option<Box<dyn FontProgram>>,
    error: Option<Error>,
}

impl OpenTypeFontProgram {
    /// Java decodes the stream during `parseFont()`. A failure there leaves a
    /// program that is not parsed, so `source` may be an error.
    pub fn parse(source: Result<ByteSource>, kind: OpenTypeKind) -> Self {
        match open(source, kind) {
            Ok(font) => OpenTypeFontProgram {
                error: font.parse_error().cloned(),
                font: Some(font),
            },
            Err(error) => OpenTypeFontProgram {
                font: None,
                error: Some(error),
            },
        }
    }

    fn font(&self) -> Result<&dyn FontProgram> {
        self.font.as_deref().ok_or_else(not_parsed)
    }
}

fn open(source: Result<ByteSource>, kind: OpenTypeKind) -> Result<Box<dyn FontProgram>> {
    let source = source?;
    Ok(match kind {
        OpenTypeKind::Cff { cmap, is_subset } => {
            Box::new(CffFontProgram::parse(cff_table(source)?, cmap, is_subset))
        }
        OpenTypeKind::CidFontType2 { cmap, cid_to_gid } => {
            Box::new(CidFontType2Program::parse(source, cmap, cid_to_gid?))
        }
        OpenTypeKind::TrueType {
            is_symbolic,
            encoding,
        } => Box::new(TrueTypeFontProgram::parse(source, is_symbolic, encoding)),
    })
}

fn cff_table(source: ByteSource) -> Result<ByteSource> {
    let mut input = FontInput::new(source);
    input.skip(4)?; // version
    let num_tables = read_u32(&mut input, 2)?;
    input.skip(6)?;
    for _ in 0..num_tables {
        let name = read_u32(&mut input, 4)?;
        input.skip(4)?; // checksum
        let offset = read_u32(&mut input, 4)?;
        let length = read_u32(&mut input, 4)?;
        if name == CFF {
            return input.source().stream(offset.into(), length.into());
        }
    }
    Err(Error::io(
        "Can't locate \"CFF \" table in CFF OpenType font program.",
    ))
}

/// Reads 0xFF behind the end of the stream.
fn read_u32(input: &mut FontInput, size: usize) -> Parsed<u32> {
    (0..size).try_fold(0, |value, _| {
        Ok(value << 8 | u32::from(input.read_byte()?.unwrap_or(0xFF)))
    })
}

impl FontProgram for OpenTypeFontProgram {
    fn parse_error(&self) -> Option<&Error> {
        self.error.as_ref()
    }

    fn is_successful_parsing(&self) -> bool {
        self.error.is_none()
    }

    fn width(&self, code: i32) -> Result<f32> {
        self.font()?.width(code)
    }

    fn glyph_width(&self, glyph_name: &str) -> Result<f32> {
        self.font()?.glyph_width(glyph_name)
    }

    fn contains_code(&self, code: i32) -> Result<bool> {
        self.font()?.contains_code(code)
    }

    fn contains_glyph(&self, glyph_name: &str) -> Result<bool> {
        self.font()?.contains_glyph(glyph_name)
    }

    fn contains_cid(&self, cid: i32) -> Result<bool> {
        self.font()?.contains_cid(cid)
    }

    fn glyph_name(&self, code: i32) -> Result<Option<&str>> {
        self.font()?.glyph_name(code)
    }

    fn cid_list(&self) -> Result<Vec<i32>> {
        self.font()?.cid_list()
    }

    fn char_set(&self) -> Result<BTreeSet<&str>> {
        self.font()?.char_set()
    }

    fn as_true_type(&self) -> Option<&TrueTypeFontProgram> {
        self.font.as_ref()?.as_true_type()
    }

    fn as_cff_type1(&self) -> Option<&CffType1FontProgram> {
        self.font.as_ref()?.as_cff_type1()
    }
}
