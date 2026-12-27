// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! PDF object parser, ported from veraPDF-parser v1.30.4.

pub mod cos;
pub mod document;
mod embedded_file;
pub mod encryption;
pub mod error;
pub mod filter;
mod incremental_update;
pub mod java;
pub mod limits;
pub mod parser;
pub mod source;
pub mod stream;

pub use document::{Document, OpenOptions};
pub use embedded_file::EmbeddedFile;
pub use error::{Error, Result};
pub use incremental_update::{PdfDate, UpdateError, UpdateOptions};
pub use limits::Limits;
