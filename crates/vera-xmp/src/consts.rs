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
// Ported from veraPDF-library v1.30.4: xmp-core/src/main/java/org/verapdf/xmp/XMPConst.java

//! Namespaces and names of XMP.

pub const NS_XML: &str = "http://www.w3.org/XML/1998/namespace";
pub const NS_RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub const NS_DC: &str = "http://purl.org/dc/elements/1.1/";
pub const NS_IPTCCORE: &str = "http://iptc.org/std/Iptc4xmpCore/1.0/xmlns/";
pub const NS_IPTCEXT: &str = "http://iptc.org/std/Iptc4xmpExt/2008-02-29/";
pub const NS_DICOM: &str = "http://ns.adobe.com/DICOM/";
pub const NS_PLUS: &str = "http://ns.useplus.org/ldf/xmp/1.0/";
pub const NS_X: &str = "adobe:ns:meta/";
pub const NS_IX: &str = "http://ns.adobe.com/iX/1.0/";
pub const NS_XMP: &str = "http://ns.adobe.com/xap/1.0/";
pub const NS_XMP_RIGHTS: &str = "http://ns.adobe.com/xap/1.0/rights/";
pub const NS_XMP_MM: &str = "http://ns.adobe.com/xap/1.0/mm/";
pub const NS_XMP_BJ: &str = "http://ns.adobe.com/xap/1.0/bj/";
pub const NS_XMP_NOTE: &str = "http://ns.adobe.com/xmp/note/";
pub const NS_PDF: &str = "http://ns.adobe.com/pdf/1.3/";
pub const NS_PDFX: &str = "http://ns.adobe.com/pdfx/1.3/";
pub const NS_PDFX_ID: &str = "http://www.npes.org/pdfx/ns/id/";
pub const NS_PDFA_SCHEMA: &str = "http://www.aiim.org/pdfa/ns/schema#";
pub const NS_PDFA_PROPERTY: &str = "http://www.aiim.org/pdfa/ns/property#";
pub const NS_PDFA_TYPE: &str = "http://www.aiim.org/pdfa/ns/type#";
pub const NS_PDFA_FIELD: &str = "http://www.aiim.org/pdfa/ns/field#";
pub const NS_PDFA_ID: &str = "http://www.aiim.org/pdfa/ns/id/";
pub const NS_PDFUA_ID: &str = "http://www.aiim.org/pdfua/ns/id/";
pub const NS_PDFA_EXTENSION: &str = "http://www.aiim.org/pdfa/ns/extension/";
pub const NS_PHOTOSHOP: &str = "http://ns.adobe.com/photoshop/1.0/";
pub const NS_PSALBUM: &str = "http://ns.adobe.com/album/1.0/";
pub const NS_EXIF: &str = "http://ns.adobe.com/exif/1.0/";
pub const NS_EXIFX: &str = "http://cipa.jp/exif/1.0/";
pub const NS_EXIF_AUX: &str = "http://ns.adobe.com/exif/1.0/aux/";
pub const NS_TIFF: &str = "http://ns.adobe.com/tiff/1.0/";
pub const NS_PNG: &str = "http://ns.adobe.com/png/1.0/";
pub const NS_JPEG: &str = "http://ns.adobe.com/jpeg/1.0/";
pub const NS_JP2K: &str = "http://ns.adobe.com/jp2k/1.0/";
pub const NS_CAMERARAW: &str = "http://ns.adobe.com/camera-raw-settings/1.0/";
pub const NS_ADOBESTOCKPHOTO: &str = "http://ns.adobe.com/StockPhoto/1.0/";
pub const NS_CREATOR_ATOM: &str = "http://ns.adobe.com/creatorAtom/1.0/";
pub const NS_ASF: &str = "http://ns.adobe.com/asf/1.0/";
pub const NS_WAV: &str = "http://ns.adobe.com/xmp/wav/1.0/";
pub const NS_BWF: &str = "http://ns.adobe.com/bwf/bext/1.0/";
pub const NS_RIFFINFO: &str = "http://ns.adobe.com/riff/info/";
pub const NS_SCRIPT: &str = "http://ns.adobe.com/xmp/1.0/Script/";
pub const NS_TXMP: &str = "http://ns.adobe.com/TransformXMP/";
pub const NS_SWF: &str = "http://ns.adobe.com/swf/1.0/";
pub const NS_DM: &str = "http://ns.adobe.com/xmp/1.0/DynamicMedia/";
pub const NS_TRANSIENT: &str = "http://ns.adobe.com/xmp/transient/1.0/";
pub const TYPE_IDENTIFIERQUAL: &str = "http://ns.adobe.com/xmp/Identifier/qual/1.0/";
pub const TYPE_DIMENSIONS: &str = "http://ns.adobe.com/xap/1.0/sType/Dimensions#";
pub const TYPE_TEXT: &str = "http://ns.adobe.com/xap/1.0/t/";
pub const TYPE_PAGEDFILE: &str = "http://ns.adobe.com/xap/1.0/t/pg/";
pub const TYPE_GRAPHICS: &str = "http://ns.adobe.com/xap/1.0/g/";
pub const TYPE_IMAGE: &str = "http://ns.adobe.com/xap/1.0/g/img/";
pub const TYPE_FONT: &str = "http://ns.adobe.com/xap/1.0/sType/Font#";
pub const TYPE_RESOURCEEVENT: &str = "http://ns.adobe.com/xap/1.0/sType/ResourceEvent#";
pub const TYPE_RESOURCEREF: &str = "http://ns.adobe.com/xap/1.0/sType/ResourceRef#";
pub const TYPE_ST_VERSION: &str = "http://ns.adobe.com/xap/1.0/sType/Version#";
pub const TYPE_ST_JOB: &str = "http://ns.adobe.com/xap/1.0/sType/Job#";
pub const TYPE_MANIFESTITEM: &str = "http://ns.adobe.com/xap/1.0/sType/ManifestItem#";

pub const X_DEFAULT: &str = "x-default";
pub const XML_LANG: &str = "xml:lang";

pub(crate) const NS_DC_DEPRECATED: &str = "http://purl.org/dc/1.1/";
pub(crate) const ARRAY_ITEM_NAME: &str = "[]";
pub(crate) const RDF_TYPE: &str = "rdf:type";
pub(crate) const XMP_PI: &str = "xpacket";
pub(crate) const TAG_XMPMETA: &str = "xmpmeta";
pub(crate) const TAG_XAPMETA: &str = "xapmeta";
