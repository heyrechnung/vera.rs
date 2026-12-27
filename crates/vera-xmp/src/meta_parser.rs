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
// xmp-core/src/main/java/org/verapdf/xmp/impl/XMPMetaParser.java

use std::borrow::Cow;

use crate::byte_buffer::Encoding;
use crate::consts::{NS_RDF, NS_X, TAG_XAPMETA, TAG_XMPMETA, XMP_PI};
use crate::error::{XmpError, XmpErrorCode};
use crate::fix_ascii_controls::fix_ascii_controls;
use crate::latin1_converter;
use crate::limits::XmpLimits;
use crate::namespace_registry::NamespaceRegistry;
use crate::parse_rdf;
use crate::xml::{self, Document, NodeId, NodeKind, XmlError};
use crate::xmp_node::XmpTree;

pub(crate) struct ParsedPacket {
    pub tree: XmpTree,
    pub packet_header: Option<String>,
    pub actual_encoding: Option<&'static str>,
}

/// Reads a packet. Without an rdf:RDF element the result is empty, even the header and the
/// encoding are missing then.
pub(crate) fn parse(
    bytes: &[u8],
    registry: &mut NamespaceRegistry,
    limits: &XmpLimits,
) -> Result<ParsedPacket, XmpError> {
    let (document, encoding) = parse_xml(bytes, limits)?;
    let mut packet_header = None;
    match find_root_node(&document, &document.children, &mut packet_header) {
        Some(rdf) => Ok(ParsedPacket {
            tree: parse_rdf::parse(&document, rdf, registry, limits)?,
            packet_header: packet_header.map(str::to_owned),
            actual_encoding: Some(encoding),
        }),
        None => Ok(ParsedPacket {
            tree: XmpTree::new(),
            packet_header: None,
            actual_encoding: None,
        }),
    }
}

/// Parses the packet as it is. If that fails, repairs Latin-1 bytes and control characters and
/// tries again with the encoding guessed from the first bytes.
fn parse_xml(bytes: &[u8], limits: &XmpLimits) -> Result<(Document, &'static str), XmpError> {
    match xml::parse_bytes(bytes, limits) {
        Ok(result) => return Ok(result),
        Err(XmlError::Refused(error)) => return Err(error),
        Err(XmlError::Malformed) => {}
    }
    let encoding = Encoding::detect(bytes);
    let repaired = if encoding == Encoding::Utf8 {
        Cow::Owned(latin1_converter::convert(bytes))
    } else {
        Cow::Borrowed(bytes)
    };
    let bad_xml = || XmpError::new(XmpErrorCode::BadXml, "XML parsing failure");
    let text = xml::decode_with_replacement(&repaired, encoding).ok_or_else(bad_xml)?;
    match xml::parse_text(&fix_ascii_controls(&text), limits) {
        Ok(document) => Ok((document, encoding.name())),
        Err(XmlError::Refused(error)) => Err(error),
        Err(XmlError::Malformed) => Err(bad_xml()),
    }
}

/// Finds rdf:RDF and the last xpacket processing instruction before it. The search ends with
/// the first x:xmpmeta or x:xapmeta element.
fn find_root_node<'a>(
    document: &'a Document,
    children: &[NodeId],
    packet_header: &mut Option<&'a str>,
) -> Option<NodeId> {
    for &child in children {
        match document.node(child) {
            NodeKind::ProcessingInstruction { target, data } => {
                if target == XMP_PI {
                    *packet_header = Some(data);
                }
            }
            NodeKind::Element(element) => {
                let local = element.name.local();
                let namespace = element.namespace.as_deref();
                if matches!(local, Some(TAG_XMPMETA | TAG_XAPMETA)) && namespace == Some(NS_X) {
                    return find_root_node(document, &element.children, packet_header);
                }
                if local == Some("RDF") && namespace == Some(NS_RDF) {
                    return Some(child);
                }
                let found = find_root_node(document, &element.children, packet_header);
                if found.is_some() {
                    return found;
                }
            }
            NodeKind::Text(_) | NodeKind::CData => {}
        }
    }
    None
}
