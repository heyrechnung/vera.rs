// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/exceptions

use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

/// The variants mirror how far a Java exception travels in veraPDF.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// `IOException`: usually handled locally, the object or stream is missing.
    Io(String),
    /// `InvalidPasswordException`: the document is encrypted and cannot be read.
    InvalidPassword(String),
    /// `RuntimeException`: ends the whole validation without a result.
    Runtime(String),
    /// A resource limit of this port was reached; veraPDF has no such limit.
    Limit(&'static str),
}

impl Error {
    pub fn io(message: impl Into<String>) -> Self {
        Error::Io(message.into())
    }

    pub fn runtime(message: impl Into<String>) -> Self {
        Error::Runtime(message.into())
    }

    /// True for errors that a Java `catch (IOException e)` would handle.
    pub fn is_io(&self) -> bool {
        matches!(self, Error::Io(_) | Error::InvalidPassword(_))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(message) | Error::InvalidPassword(message) | Error::Runtime(message) => {
                f.write_str(message)
            }
            Error::Limit(name) => write!(f, "resource limit reached: {name}"),
        }
    }
}

impl std::error::Error for Error {}
