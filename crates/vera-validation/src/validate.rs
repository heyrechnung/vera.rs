// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use std::sync::Arc;

use vera_parser::OpenOptions;

use crate::profile::Profile;
use crate::validator::{ValidationResult, ValidatorConfig};
use crate::{Flavour, ModelParser};

#[derive(Debug, Clone)]
pub struct ValidationOptions {
    /// `None` takes the flavour that the metadata declares.
    pub flavour: Option<Flavour>,
    /// Used if the metadata declares no known flavour.
    pub default_flavour: Flavour,
    pub open: OpenOptions,
    pub config: ValidatorConfig,
}

impl Default for ValidationOptions {
    fn default() -> Self {
        ValidationOptions {
            flavour: None,
            default_flavour: Flavour::Pdfa3B,
            open: OpenOptions::default(),
            config: ValidatorConfig::default(),
        }
    }
}

/// Validates a PDF. `profile.flavour` of the result is the flavour that was
/// checked.
///
/// ```
/// use vera_validation::{ValidationOptions, ValidationStatus, validate};
///
/// let result = validate(b"no PDF".as_slice(), &ValidationOptions::default());
/// assert!(matches!(result.status, ValidationStatus::NotChecked(_)));
/// ```
pub fn validate(bytes: impl Into<Arc<[u8]>>, options: &ValidationOptions) -> ValidationResult {
    let default = options.flavour.unwrap_or(options.default_flavour);
    match ModelParser::open(bytes, &options.open) {
        Ok(parser) => {
            let declared = parser.detected_flavour().unwrap_or(default);
            parser.validate(options.flavour.unwrap_or(declared), &options.config)
        }
        Err(error) => ValidationResult::failed(Profile::for_flavour(default), error),
    }
}
