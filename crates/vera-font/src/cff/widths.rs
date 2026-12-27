// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CharStringsWidths.java,
// CFFCharStringsHandler.java

use vera_parser::Error;
use vera_parser::source::SourceKind;

use super::charstring::{CffNumber, PaddedBytes, type1, type2};
use super::index::{CffIndex, pad};
use crate::input::{Fault, Parsed};

pub(super) const DEFAULT_FONT_MATRIX: [f32; 6] = [0.001, 0.0, 0.0, 0.001, 0.0, 0.0];

const DEFAULT_WIDTH: f32 = -1.0;

/// `CFFCharStringsHandler.MAX_BUFFER_SIZE`
const MEMORY_THRESHOLD: usize = 10240;

/// Charstrings from 10 KB on are read at an offset that is computed from the
/// last `CharStrings` operator. A Font DICT can change that offset.
#[derive(Debug)]
pub(super) struct CharStrings {
    index: CffIndex,
    offset: i64,
}

impl CharStrings {
    pub fn new(index: CffIndex, offset: i64) -> Self {
        CharStrings { index, offset }
    }

    pub fn len(&self) -> usize {
        self.index.len()
    }

    fn get(&self, gid: i32) -> Parsed<PaddedBytes<'_>> {
        let item = match usize::try_from(gid) {
            Ok(item) if item < self.index.len() => item,
            _ => return Ok(PaddedBytes::default()),
        };
        if self.index.data_len() < MEMORY_THRESHOLD {
            return self.index.get(gid);
        }
        let start = self.offset.wrapping_add(self.index.position(item));
        let end = self.offset.wrapping_add(self.index.position(item + 1));
        let source = self.index.source();
        let bytes = usize::try_from(start)
            .map_err(|_| Fault::io("Can't seek for negative offset"))
            .and_then(|start| {
                source
                    .as_slice()
                    .get(start..)
                    .ok_or_else(|| match source.kind() {
                        SourceKind::File => {
                            Fault::runtime("Destination offset is greater than stream length")
                        }
                        SourceKind::Memory => Fault::io("Can't seek behind the end"),
                    })
            })?;
        let size = usize::try_from(end.wrapping_sub(start) as i32)
            .map_err(|_| Fault::runtime("Charstring ends before its start"))?;
        Ok(pad(bytes, size))
    }
}

/// What a charstring needs from its Font DICT and Private DICT.
#[derive(Debug, Clone)]
pub(super) struct FontDict {
    pub font_matrix: [f32; 6],
    pub local_subrs: Option<CffIndex>,
    pub bias: i32,
    pub default_width: i32,
    pub nominal_width: i32,
}

/// `getBias`
pub(super) fn subr_bias(count: usize) -> i32 {
    match count {
        ..1240 => 107,
        1240..33900 => 1131,
        _ => 32768,
    }
}

#[derive(Debug)]
pub(super) struct CharStringsWidths {
    pub char_strings: CharStrings,
    pub char_string_type: i32,
    pub global_subrs: CffIndex,
    pub font_dicts: Vec<FontDict>,
    /// Index into `font_dicts` for each glyph. Without it the first one is
    /// used.
    pub fd_select: Option<Vec<u8>>,
    subset_widths: Option<Vec<f32>>,
}

impl CharStringsWidths {
    pub fn new(
        char_strings: CharStrings,
        char_string_type: i32,
        global_subrs: CffIndex,
        font_dicts: Vec<FontDict>,
        fd_select: Option<Vec<u8>>,
    ) -> Self {
        CharStringsWidths {
            char_strings,
            char_string_type,
            global_subrs,
            font_dicts,
            fd_select,
            subset_widths: None,
        }
    }

    /// Computes all widths. For a font that is not a subset this happens in
    /// `width`, so a broken charstring only matters if the glyph is used.
    pub fn read_subset(&mut self) -> Parsed<()> {
        let widths = (0..self.char_strings.len())
            .map(|gid| self.compute_width(gid as i32))
            .collect::<Parsed<Vec<f32>>>()?;
        self.subset_widths = Some(widths);
        Ok(())
    }

    /// A glyph that is not in the font has no width in a subset and the
    /// default width otherwise.
    pub fn width(&self, gid: i32) -> Parsed<f32> {
        match &self.subset_widths {
            Some(widths) => Ok(usize::try_from(gid)
                .ok()
                .and_then(|gid| widths.get(gid).copied())
                .unwrap_or(DEFAULT_WIDTH)),
            None => self.compute_width(gid),
        }
    }

    fn compute_width(&self, gid: i32) -> Parsed<f32> {
        // a broken charstring has the width -1 plus nominalWidthX
        let width = match self.char_string_width(gid) {
            Err(fault) if fault.is_io_or_index() => Some(CffNumber::Real(DEFAULT_WIDTH)),
            width => width?,
        };
        let Some(dict) = self.font_dict(gid) else {
            return Ok(DEFAULT_WIDTH);
        };
        let width = match width {
            Some(width) => width.real() + dict.nominal_width as f32,
            None => dict.default_width as f32,
        };
        // compares bits like Java: -0 is not 0
        if dict.font_matrix.map(f32::to_bits) == DEFAULT_FONT_MATRIX.map(f32::to_bits) {
            Ok(width)
        } else {
            Ok(width * (dict.font_matrix[0] * 1000.0))
        }
    }

    fn char_string_width(&self, gid: i32) -> Parsed<Option<CffNumber>> {
        let budget = self.char_strings.index.source().budget();
        let char_string = self.char_strings.get(gid)?;
        match self.char_string_type {
            1 => type1::char_string_width(char_string, None, budget),
            2 => {
                let dict = self.font_dict(gid).ok_or(Fault::Index)?;
                let local_subrs = type2::Subroutines {
                    index: dict.local_subrs.as_ref(),
                    bias: dict.bias,
                };
                let global_subrs = type2::Subroutines {
                    index: Some(&self.global_subrs),
                    bias: subr_bias(self.global_subrs.len()),
                };
                type2::char_string_width(char_string, &local_subrs, &global_subrs, budget)
            }
            _ => Err(Error::io("Can't process CharString of this type").into()),
        }
    }

    fn font_dict(&self, gid: i32) -> Option<&FontDict> {
        let index = match &self.fd_select {
            Some(fd_select) => (*fd_select.get(usize::try_from(gid).ok()?)?).into(),
            None => 0,
        };
        self.font_dicts.get(index)
    }
}
