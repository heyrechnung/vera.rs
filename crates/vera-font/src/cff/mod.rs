// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/font/cff

//! Compact Font Format programs.

pub(crate) mod charstring;
mod cid_font;
mod dict;
mod index;
mod program;
mod type1_font;
mod widths;

pub use program::CffFontProgram;
pub use type1_font::CffType1FontProgram;
