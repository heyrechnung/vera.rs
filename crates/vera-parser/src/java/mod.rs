// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! Behaviour of JDK 11 classes that is visible in validation results. The
//! reference container runs JDK 11.

mod calendar;
mod hash_map;
mod text;

pub use calendar::{gregorian_millis, parse_digit};
pub use hash_map::{Iter, JavaHash, JavaHashMap};
pub use text::{compare_strings, decode_latin1, decode_utf8, decode_utf16be, latin1_hash};
