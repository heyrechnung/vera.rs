// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos
//! PDF objects.

mod array;
pub mod char_table;
mod compare;
mod convert;
mod dictionary;
mod filters;
mod indirect;
mod key;
mod name;
mod object;
mod pdf_doc_encoding;
mod stream;
mod string;
mod text;
mod trailer;

pub use array::CosArray;
pub use convert::{parse_date, real_array};
pub use dictionary::CosDictionary;
pub use filters::{CosFilters, DecodeStep};
pub use indirect::{CosIndirect, ObjectResolver};
pub use key::CosKey;
pub use name::Name;
pub use object::{CosObject, CosType, CosValue, ObjectSpacing};
pub(crate) use stream::StreamDecryptor;
pub use stream::{CosStream, FilterFlags};
pub use string::CosString;
pub use trailer::CosTrailer;
