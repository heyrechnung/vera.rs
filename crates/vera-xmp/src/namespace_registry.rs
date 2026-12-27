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
// xmp-core/src/main/java/org/verapdf/xmp/impl/XMPSchemaRegistryImpl.java

use std::collections::HashMap;
use std::sync::Arc;

use crate::consts;
use crate::error::{XmpError, XmpErrorCode};
use crate::utils::is_xml_name_ns;

/// Prefixes include the colon.
const STANDARD_NAMESPACES: &[(&str, &str)] = &[
    (consts::NS_XML, "xml:"),
    (consts::NS_RDF, "rdf:"),
    (consts::NS_DC, "dc:"),
    (consts::NS_IPTCCORE, "Iptc4xmpCore:"),
    (consts::NS_IPTCEXT, "Iptc4xmpExt:"),
    (consts::NS_DICOM, "DICOM:"),
    (consts::NS_PLUS, "plus:"),
    (consts::NS_X, "x:"),
    (consts::NS_IX, "iX:"),
    (consts::NS_XMP, "xmp:"),
    (consts::NS_XMP_RIGHTS, "xmpRights:"),
    (consts::NS_XMP_MM, "xmpMM:"),
    (consts::NS_XMP_BJ, "xmpBJ:"),
    (consts::NS_XMP_NOTE, "xmpNote:"),
    (consts::NS_PDF, "pdf:"),
    (consts::NS_PDFX, "pdfx:"),
    (consts::NS_PDFX_ID, "pdfxid:"),
    (consts::NS_PDFA_SCHEMA, "pdfaSchema:"),
    (consts::NS_PDFA_PROPERTY, "pdfaProperty:"),
    (consts::NS_PDFA_TYPE, "pdfaType:"),
    (consts::NS_PDFA_FIELD, "pdfaField:"),
    (consts::NS_PDFA_ID, "pdfaid:"),
    (consts::NS_PDFA_EXTENSION, "pdfaExtension:"),
    (consts::NS_PHOTOSHOP, "photoshop:"),
    (consts::NS_PSALBUM, "album:"),
    (consts::NS_EXIF, "exif:"),
    (consts::NS_EXIFX, "exifEX:"),
    (consts::NS_EXIF_AUX, "aux:"),
    (consts::NS_TIFF, "tiff:"),
    (consts::NS_PNG, "png:"),
    (consts::NS_JPEG, "jpeg:"),
    (consts::NS_JP2K, "jp2k:"),
    (consts::NS_CAMERARAW, "crs:"),
    (consts::NS_ADOBESTOCKPHOTO, "bmsp:"),
    (consts::NS_CREATOR_ATOM, "creatorAtom:"),
    (consts::NS_ASF, "asf:"),
    (consts::NS_WAV, "wav:"),
    (consts::NS_BWF, "bext:"),
    (consts::NS_RIFFINFO, "riffinfo:"),
    (consts::NS_SCRIPT, "xmpScript:"),
    (consts::NS_TXMP, "txmp:"),
    (consts::NS_SWF, "swf:"),
    (consts::NS_DM, "xmpDM:"),
    (consts::NS_TRANSIENT, "xmpx:"),
    (consts::TYPE_TEXT, "xmpT:"),
    (consts::TYPE_PAGEDFILE, "xmpTPg:"),
    (consts::TYPE_GRAPHICS, "xmpG:"),
    (consts::TYPE_IMAGE, "xmpGImg:"),
    (consts::TYPE_FONT, "stFnt:"),
    (consts::TYPE_DIMENSIONS, "stDim:"),
    (consts::TYPE_RESOURCEEVENT, "stEvt:"),
    (consts::TYPE_RESOURCEREF, "stRef:"),
    (consts::TYPE_ST_VERSION, "stVer:"),
    (consts::TYPE_ST_JOB, "stJob:"),
    (consts::TYPE_MANIFESTITEM, "stMfs:"),
    (consts::TYPE_IDENTIFIERQUAL, "xmpidq:"),
];

/// The namespaces known so far and the prefix each of them has in property names.
///
/// One registry serves all packets of a document. A packet that fails to parse may have
/// registered namespaces, too.
#[derive(Clone, Debug)]
pub struct NamespaceRegistry {
    namespace_to_prefix: HashMap<Arc<str>, Arc<str>>,
    prefix_to_namespace: HashMap<Arc<str>, Arc<str>>,
    /// Last number used to make a prefix unique. Prefixes are never removed, so all lower
    /// numbers stay taken.
    last_numbers: HashMap<Arc<str>, usize>,
}

impl Default for NamespaceRegistry {
    fn default() -> Self {
        NamespaceRegistry::new()
    }
}

impl NamespaceRegistry {
    /// A registry with the standard namespaces.
    pub fn new() -> Self {
        let mut registry = NamespaceRegistry {
            namespace_to_prefix: HashMap::new(),
            prefix_to_namespace: HashMap::new(),
            last_numbers: HashMap::new(),
        };
        for &(namespace, prefix) in STANDARD_NAMESPACES {
            registry.insert(Arc::from(namespace), Arc::from(prefix));
        }
        registry
    }

    fn insert(&mut self, namespace: Arc<str>, prefix: Arc<str>) {
        self.namespace_to_prefix
            .insert(namespace.clone(), prefix.clone());
        self.prefix_to_namespace.insert(prefix, namespace);
    }

    /// Returns the prefix of a namespace, including the colon.
    pub fn namespace_prefix(&self, namespace: &str) -> Option<&str> {
        self.namespace_to_prefix
            .get(namespace)
            .map(|prefix| &**prefix)
    }

    /// Returns the namespace of a prefix, given with its colon.
    pub fn namespace_uri(&self, prefix: &str) -> Option<&str> {
        self.prefix_to_namespace
            .get(prefix)
            .map(|namespace| &**namespace)
    }

    /// All namespaces with their prefixes, in no particular order.
    pub fn namespaces(&self) -> impl Iterator<Item = (&str, &str)> {
        self.namespace_to_prefix
            .iter()
            .map(|(namespace, prefix)| (&**namespace, &**prefix))
    }

    /// Returns the registered prefix of a namespace. A new namespace gets the suggested prefix,
    /// or a numbered variant of it if another namespace has that prefix.
    pub(crate) fn register_namespace(
        &mut self,
        namespace: &Arc<str>,
        suggested_prefix: &str,
    ) -> Result<Arc<str>, XmpError> {
        if let Some(prefix) = self.namespace_to_prefix.get(namespace) {
            return Ok(prefix.clone());
        }
        if namespace.is_empty() {
            return Err(XmpError::new(
                XmpErrorCode::BadParam,
                "Empty schema namespace URI",
            ));
        }
        if suggested_prefix.is_empty() {
            return Err(XmpError::new(XmpErrorCode::BadParam, "Empty prefix"));
        }
        if !is_xml_name_ns(suggested_prefix) {
            return Err(XmpError::new(
                XmpErrorCode::BadXml,
                "The prefix is a bad XML name",
            ));
        }
        let mut prefix: Arc<str> = Arc::from(format!("{suggested_prefix}:"));
        if self.prefix_to_namespace.contains_key(&prefix) {
            let number = self.last_numbers.entry(prefix).or_default();
            loop {
                *number += 1;
                prefix = Arc::from(format!("{suggested_prefix}_{number}_:"));
                if !self.prefix_to_namespace.contains_key(&prefix) {
                    break;
                }
            }
        }
        self.insert(namespace.clone(), prefix.clone());
        Ok(prefix)
    }
}
