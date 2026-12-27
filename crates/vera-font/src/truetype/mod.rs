// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/font/truetype

//! TrueType font programs.

mod cid_font_type2;
mod cid_to_gid;
mod cmap;
mod parser;
mod post;
mod program;

pub use cid_font_type2::CidFontType2Program;
pub use cid_to_gid::CidToGidMapping;
pub use program::{TrueTypeEncoding, TrueTypeFontProgram};
