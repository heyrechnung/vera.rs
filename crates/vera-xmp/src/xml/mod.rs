// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A small XML reader that accepts and rejects the same documents as the XML parser of JDK 11
//! in the configuration of `org.verapdf.xmp.tools.SecureXML`: namespace aware, no document
//! type declaration, no comments in the tree, secure processing limits.
//!
//! The reader reports that a document is malformed, not why. No caller needs the reason.

mod chars;
mod charsets;
mod decode;
mod document;
mod name_ranges;
mod reader;

pub(crate) use decode::decode_with_replacement;
pub(crate) use document::{Attribute, Document, Element, Name, NodeId, NodeKind};

use crate::error::XmpError;
use crate::limits::XmpLimits;

/// XML parsing failed.
#[derive(Debug)]
pub(crate) enum XmlError {
    /// The original reports an error as well.
    Malformed,
    /// The original may accept the document, this reader does not.
    Refused(XmpError),
}

/// Parses a document in the encoding its first bytes and its XML declaration name.
/// Also returns the encoding derived from the first bytes.
pub(crate) fn parse_bytes(
    bytes: &[u8],
    limits: &XmpLimits,
) -> Result<(Document, &'static str), XmlError> {
    let (text, encoding) = decode::decode_document(bytes)?;
    Ok((reader::parse(&text, limits)?, encoding))
}

/// Parses decoded text. An encoding named in the XML declaration has no effect.
pub(crate) fn parse_text(text: &str, limits: &XmpLimits) -> Result<Document, XmlError> {
    reader::parse(text, limits)
}
