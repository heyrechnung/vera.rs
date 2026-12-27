// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDMetadata.java, XMPChecker.java

use std::rc::Rc;
use std::sync::Arc;

use vera_parser::Error;
use vera_parser::limits::{Budget, Memory};
use vera_parser::source::ByteSource;
use vera_xmp::{NamespaceRegistry, XmpError, XmpLimits, XmpMeta};

use super::common::{entries, link, object_id, optional_link, unknown_link, unknown_property};
use super::xmp::XmpPackage;
use super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value, cos};
use crate::Specification;
use crate::pd::document::PdDocument;
use crate::pd::metadata::PdMetadata;

/// The namespaces of all metadata of a document and the metadata of its
/// catalog, which is read once.
pub struct MetadataState {
    namespaces: NamespaceRegistry,
    catalog: Option<CatalogMetadata>,
    /// For the packets in use, of which there are few.
    memory: Memory,
}

#[derive(Clone)]
pub(crate) enum CatalogMetadata {
    Missing,
    /// Java throws an `IOException` or an `XMPException`.
    Unreadable,
    Read(Rc<XmpMeta>),
}

impl MetadataState {
    pub fn new(namespaces: NamespaceRegistry, budget: &Arc<Budget>) -> Self {
        MetadataState {
            namespaces,
            catalog: None,
            memory: Memory::new(budget),
        }
    }

    pub(crate) fn catalog(&mut self, document: &PdDocument) -> Result<CatalogMetadata, Error> {
        if let Some(metadata) = &self.catalog {
            return Ok(metadata.clone());
        }
        let metadata = match document.catalog().metadata() {
            None => CatalogMetadata::Missing,
            Some(metadata) => match read_metadata(&metadata, &mut self.namespaces, &self.memory)? {
                Some(metadata) => CatalogMetadata::Read(metadata),
                None => CatalogMetadata::Unreadable,
            },
        };
        self.catalog = Some(metadata.clone());
        Ok(metadata)
    }
}

/// Estimated size of a packet while it is read, compared to its bytes.
const PACKET_FACTOR: usize = 12;
/// Estimated bytes of an XML node and what is made from it.
const NODE_BYTES: usize = 600;

/// `None` where Java throws an `IOException` or an `XMPException`.
pub(crate) fn read_metadata(
    metadata: &PdMetadata,
    namespaces: &mut NamespaceRegistry,
    memory: &Memory,
) -> Result<Option<Rc<XmpMeta>>, Error> {
    let bytes = match metadata.stream() {
        Ok(Some(mut stream)) => ByteSource::memory_from_stream(stream.as_mut(), memory.budget()),
        Ok(None) => return Ok(None),
        Err(error) => Err(error),
    };
    let bytes = match bytes {
        Ok(bytes) => bytes,
        Err(error) if error.is_io() => return Ok(None),
        Err(error) => return Err(error),
    };
    memory.grow_to(bytes.len().saturating_mul(PACKET_FACTOR))?;
    let limits = memory.budget().limits();
    let max_memory = usize::try_from(limits.max_memory_bytes).unwrap_or(usize::MAX);
    let limits = XmpLimits {
        max_depth: limits.max_tree_depth,
        max_nodes: max_memory / NODE_BYTES,
        max_name_bytes: max_memory / 8,
    };
    match XmpMeta::parse(bytes.as_slice(), namespaces, &limits) {
        Ok(metadata) => Ok(Some(Rc::new(metadata))),
        Err(error) => xmp_error(error),
    }
}

/// `Ok(None)` for an `XMPException`.
pub(crate) fn xmp_error<T>(error: XmpError) -> Result<Option<T>, Error> {
    match error {
        XmpError::Xmp { .. } => Ok(None),
        XmpError::Limit(name) => Err(Error::Limit(name)),
        XmpError::UnsupportedEncoding => Err(Error::Limit("encodings of XMP packets")),
    }
}

const METADATA: &str = "PDMetadata";

struct Metadata {
    metadata: PdMetadata,
    is_main: bool,
}

pub(super) fn metadata_object(metadata: PdMetadata, is_main: bool) -> Object {
    Rc::new(Metadata { metadata, is_main })
}

impl Metadata {
    fn filter(&self) -> Option<String> {
        let filters = self.metadata.filters();
        let names: Vec<String> = filters.iter().map(|name| name.value()).collect();
        (!names.is_empty()).then(|| names.join(" "))
    }

    fn xmp_package(&self, context: &mut ValidationContext) -> Links {
        let state = &mut context.metadata;
        if self.is_main {
            return link(Rc::new(match state.catalog(&context.pd_document)? {
                CatalogMetadata::Read(metadata) => XmpPackage::main(Some(metadata), true),
                _ => XmpPackage::main(None, false),
            }));
        }
        let own = read_metadata(&self.metadata, &mut state.namespaces, &state.memory)?;
        if context.flavour.specification() == Specification::Iso19005_1 {
            return Ok(Vec::new());
        }
        let Some(own) = own else {
            return link(Rc::new(XmpPackage::other(None, false, None)));
        };
        link(Rc::new(match state.catalog(&context.pd_document)? {
            CatalogMetadata::Read(main) => XmpPackage::other(Some(own), true, Some(&main)),
            CatalogMetadata::Missing => XmpPackage::other(Some(own), true, None),
            CatalogMetadata::Unreadable => XmpPackage::other(None, false, None),
        }))
    }
}

impl ModelObject<ValidationContext> for Metadata {
    fn object_type(&self) -> &'static str {
        METADATA
    }

    fn id(&self) -> Option<String> {
        object_id(self.metadata.object(), METADATA)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "Filter" => Ok(self.filter().into()),
            "isCatalogMetadata" => Ok(self.is_main.into()),
            "entries" => entries(self.metadata.object()),
            _ => unknown_property(METADATA, name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "XMPPackage" => self.xmp_package(context),
            "stream" => optional_link(
                self.metadata
                    .cos_stream()
                    .map(|stream| cos::stream(&stream))
                    .transpose()?,
            ),
            _ => unknown_link(METADATA, name),
        }
    }
}
