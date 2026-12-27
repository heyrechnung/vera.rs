// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! The object model the validation rules are written against.

mod associated_files;
mod color;
mod common;
pub mod content;
mod content_links;
mod context;
mod cos;
pub mod font;
mod metadata;
mod object;
mod pd;
mod types;
mod x_object;
pub mod xmp;

pub use associated_files::AssociatedFiles;
pub use content_links::{ContentObject, page_content_stream};
pub use context::ValidationContext;
pub use object::{LinkedObjects, ModelError, ModelObject, ModelRef, ModelResult, Value};
pub use types::ModelType;

pub(crate) use cos::CosDocument;
pub use cos::EmbeddingDepth;
pub(crate) use metadata::{read_metadata, xmp_error};

pub type Object = ModelRef<ValidationContext>;
pub type Link = LinkedObjects<ValidationContext>;
pub type Links = ModelResult<Vec<Option<Object>>>;
