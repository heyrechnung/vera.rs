// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: CIDFontType2Program.java

use std::sync::Arc;

use vera_parser::source::ByteSource;
use vera_parser::{Error, Result};

use super::cid_to_gid::CidToGidMapping;
use super::parser::TrueTypeTables;
use crate::program::{CidMapping, FontProgram, not_parsed};

/// TrueType program of a CIDFontType2 font.
#[derive(Debug)]
pub struct CidFontType2Program {
    cmap: Option<Arc<dyn CidMapping>>,
    cid_to_gid: CidToGidMapping,
    tables: Result<TrueTypeTables>,
}

impl CidFontType2Program {
    pub fn parse(
        source: ByteSource,
        cmap: Option<Arc<dyn CidMapping>>,
        cid_to_gid: CidToGidMapping,
    ) -> Self {
        CidFontType2Program {
            cmap,
            cid_to_gid,
            tables: TrueTypeTables::parse(source),
        }
    }

    fn tables(&self) -> Result<&TrueTypeTables> {
        self.tables.as_ref().map_err(|_| not_parsed())
    }

    fn cmap(&self) -> Result<&dyn CidMapping> {
        self.cmap
            .as_deref()
            .ok_or_else(|| Error::runtime("CIDFontType2 font has no CMap"))
    }
}

impl FontProgram for CidFontType2Program {
    fn parse_error(&self) -> Option<&Error> {
        self.tables.as_ref().err()
    }

    fn is_successful_parsing(&self) -> bool {
        self.tables.is_ok()
    }

    fn width(&self, code: i32) -> Result<f32> {
        let cid = self.cmap()?.to_cid(code);
        self.tables()?.width(self.cid_to_gid.gid(cid)?)
    }

    fn glyph_width(&self, _glyph_name: &str) -> Result<f32> {
        Ok(0.0)
    }

    fn contains_code(&self, code: i32) -> Result<bool> {
        let cmap = self.cmap()?;
        Ok(cmap.contains_code(code) && self.contains_cid(cmap.to_cid(code))?)
    }

    fn contains_glyph(&self, _glyph_name: &str) -> Result<bool> {
        Ok(false)
    }

    /// True for a CID that is mapped to glyph 0.
    fn contains_cid(&self, cid: i32) -> Result<bool> {
        if cid == 0 || !self.cid_to_gid.contains(cid) {
            return Ok(false);
        }
        Ok(self.cid_to_gid.gid(cid)? < self.tables()?.num_glyphs)
    }

    fn glyph_name(&self, _code: i32) -> Result<Option<&str>> {
        Ok(None)
    }

    /// With an identity mapping the list ends with the last glyph that has an
    /// own width, not with the last glyph.
    fn cid_list(&self) -> Result<Vec<i32>> {
        match &self.cid_to_gid {
            CidToGidMapping::Identity => Ok((0..)
                .zip(&self.tables()?.widths)
                .map(|(cid, _)| cid)
                .collect()),
            CidToGidMapping::Custom(mapping) => {
                let mut cids = Vec::new();
                for (cid, _) in (0..).zip(mapping) {
                    if self.contains_cid(cid)? {
                        cids.push(cid);
                    }
                }
                Ok(cids)
            }
        }
    }
}
