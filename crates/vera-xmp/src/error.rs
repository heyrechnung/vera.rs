// =================================================================================================
// ADOBE SYSTEMS INCORPORATED
// Copyright 2006 Adobe Systems Incorporated
// All Rights Reserved
//
// NOTICE:  Adobe permits you to use, modify, and distribute this file in accordance with the terms
// of the Adobe license agreement accompanying it.
// =================================================================================================
//
// The license agreement is in the file LICENSE-ADOBE of this crate.
// Ported from veraPDF-library v1.30.4:
// xmp-core/src/main/java/org/verapdf/xmp/XMPError.java,
// xmp-core/src/main/java/org/verapdf/xmp/XMPException.java

use std::borrow::Cow;
use std::fmt;

/// The codes of `XMPError` that reading can produce.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum XmpErrorCode {
    BadParam = 4,
    BadValue = 5,
    BadXPath = 102,
    BadOptions = 103,
    BadXml = 201,
    BadRdf = 202,
    BadXmp = 203,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum XmpError {
    /// The original throws an `XMPException` with this code and message.
    Xmp {
        code: XmpErrorCode,
        message: Cow<'static, str>,
    },
    /// The packet exceeds a limit of this crate. The original may accept it.
    Limit(&'static str),
    /// The XML declaration names an encoding that the original reads and this crate does not.
    UnsupportedEncoding,
}

impl XmpError {
    pub(crate) fn new(code: XmpErrorCode, message: impl Into<Cow<'static, str>>) -> Self {
        XmpError::Xmp {
            code,
            message: message.into(),
        }
    }

    /// Whether the original fails with an `XMPException`, too. Otherwise its result is unknown.
    pub fn is_xmp_exception(&self) -> bool {
        matches!(self, XmpError::Xmp { .. })
    }
}

impl fmt::Display for XmpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            XmpError::Xmp { message, .. } => f.write_str(message),
            XmpError::Limit(name) => write!(f, "XMP packet exceeds the limit for {name}"),
            XmpError::UnsupportedEncoding => f.write_str("Unsupported encoding of XMP packet"),
        }
    }
}

impl std::error::Error for XmpError {}
