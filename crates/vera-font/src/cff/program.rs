// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CFFFontProgram.java

use std::collections::BTreeSet;
use std::sync::Arc;

use vera_parser::source::ByteSource;
use vera_parser::{Error, Result};

use super::cid_font::CffCidFont;
use super::dict::{DictKind, DictParser};
use super::index::CffIndex;
use super::type1_font::CffType1FontProgram;
use crate::input::{Fault, FontInput, Parsed};
use crate::program::{CidMapping, FontProgram, not_parsed};

/// The first font of a CFF file.
#[derive(Debug)]
pub struct CffFontProgram {
    font: Option<CffFont>,
    error: Option<Error>,
}

#[derive(Debug)]
enum CffFont {
    Cid(Box<CffCidFont>),
    Type1(Box<CffType1FontProgram>),
}

/// The parts of a CFF file that both kinds of fonts need.
#[derive(Debug)]
pub(super) struct CffFile {
    pub source: ByteSource,
    pub strings: CffIndex,
    pub global_subrs: CffIndex,
    pub top_dict_start: i64,
    pub top_dict_end: i64,
    pub is_subset: bool,
}

impl CffFontProgram {
    /// `cmap` is the CMap of the Type 0 font, `None` for a Type 1 font.
    pub fn parse(source: ByteSource, cmap: Option<Arc<dyn CidMapping>>, is_subset: bool) -> Self {
        let mut program = CffFontProgram {
            font: None,
            error: None,
        };
        if let Err(fault) = program.parse_font(source, cmap, is_subset) {
            program.error = Some(fault.into());
        }
        program
    }

    /// Keeps a Type 1 font that is parsed only in part: its glyph names are
    /// used nevertheless.
    fn parse_font(
        &mut self,
        source: ByteSource,
        cmap: Option<Arc<dyn CidMapping>>,
        is_subset: bool,
    ) -> Parsed<()> {
        let mut input = FontInput::new(source.clone());
        input.u8()?;
        input.u8()?;
        let header_size = input.u8()?;
        input.seek(header_size.into())?;
        CffIndex::read(&mut input)?; // names
        let top_offset = input.offset();
        let top_dicts = CffIndex::read(&mut input)?;
        if top_dicts.len() == 0 {
            return Err(Fault::io("Top DICT INDEX is empty"));
        }
        let strings = CffIndex::read(&mut input)?;
        let global_subrs = CffIndex::read(&mut input)?;
        let file = CffFile {
            source,
            strings,
            global_subrs,
            top_dict_start: top_offset + top_dicts.position(0),
            top_dict_end: top_offset + top_dicts.position(1),
            is_subset,
        };
        if starts_with_ros(&top_dicts)? || contains_ros(&file)? {
            self.font = Some(CffFont::Cid(Box::new(CffCidFont::parse(&file, cmap)?)));
            Ok(())
        } else {
            let mut font = Box::new(CffType1FontProgram::new(cmap));
            let result = font.parse_font(&file);
            self.font = Some(CffFont::Type1(font));
            result
        }
    }

    fn font(&self) -> Result<&dyn FontProgram> {
        match &self.font {
            Some(CffFont::Cid(font)) => Ok(font.as_ref()),
            Some(CffFont::Type1(font)) => Ok(font.as_ref()),
            None => Err(not_parsed()),
        }
    }
}

/// Whether the operator after the first three operands is `ROS`. The size of
/// the third operand depends on its first byte, the size of the others is
/// taken for granted.
fn starts_with_ros(top_dicts: &CffIndex) -> Parsed<bool> {
    let top_dict = match top_dicts.get(0) {
        Err(Fault::Index) => return Ok(false),
        top_dict => top_dict?,
    };
    let operator = match top_dict.get(4) {
        Some(32..=246) => 5,
        Some(247..=254) => 6,
        Some(28) => 7,
        Some(29) => 9,
        _ => return Ok(false),
    };
    Ok(top_dict.get(operator) == Some(12) && top_dict.get(operator + 1) == Some(30))
}

fn contains_ros(file: &CffFile) -> Parsed<bool> {
    let mut parser = DictParser::new(file.source.clone(), &file.strings, DictKind::RosCheck);
    match parser.read_top_dict(file.top_dict_start, file.top_dict_end) {
        Err(Fault::Error(error)) if error.is_io() => Ok(false),
        result => result.map(|()| parser.contains_ros),
    }
}

impl FontProgram for CffFontProgram {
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
        match &self.font {
            Some(CffFont::Type1(font)) => font.glyph_name(code),
            Some(CffFont::Cid(_)) | None => Ok(None),
        }
    }

    fn cid_list(&self) -> Result<Vec<i32>> {
        match &self.font {
            Some(CffFont::Cid(font)) => font.cid_list(),
            Some(CffFont::Type1(_)) | None => Ok(Vec::new()),
        }
    }

    fn char_set(&self) -> Result<BTreeSet<&str>> {
        self.font()?.char_set()
    }

    fn as_cff_type1(&self) -> Option<&CffType1FontProgram> {
        match &self.font {
            Some(CffFont::Type1(font)) => Some(font),
            Some(CffFont::Cid(_)) | None => None,
        }
    }
}
