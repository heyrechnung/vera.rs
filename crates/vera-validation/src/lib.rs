// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! PDF/A validation, ported from veraPDF v1.30.4.

pub mod expression;
pub mod external;
mod flavour;
pub mod model;
mod model_parser;
pub mod pd;
pub mod profile;
mod validate;
pub mod validator;
mod xmp;

pub use flavour::{Flavour, PdfSpecification, Specification};
pub use model_parser::ModelParser;
pub use validate::{ValidationOptions, validate};
pub use validator::{Check, NotCheckedReason, RuleSummary, ValidationResult, ValidationStatus};
