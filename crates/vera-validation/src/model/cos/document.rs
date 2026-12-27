// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/cos/{GFCosDocument, GFCosTrailer, GFCosXRef}.java

use std::rc::Rc;

use vera_parser::Error;
use vera_parser::cos::{CosObject, CosType};
use vera_parser::java::decode_latin1;

use super::super::associated_files::register_associated_files;
use super::super::common::{knows_key, link, optional_link, unknown_link, unknown_property};
use super::super::pd::{document_object, encryption_object};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use super::CosIndirect;
use super::dictionary::{dictionary_links, dictionary_property};
use super::file_specification::file_specification;
use super::info::info;
use crate::Specification;

const COS_DOCUMENT: &str = "CosDocument";

/// The root of the model.
pub(crate) struct CosDocument {
    /// Empty if `Root` is no dictionary.
    catalog: CosObject,
    indirect_objects: usize,
    is_linearized: bool,
}

impl CosDocument {
    /// Loads all objects of the document.
    pub fn new(context: &mut ValidationContext) -> Result<Self, Error> {
        let document = &context.document;
        let root = document.trailer().root().unwrap_or_default().direct_base();
        let is_linearized = !document
            .trailer()
            .object()
            .same_object(document.last_trailer().object())
            && document.is_linearized();
        let indirect_objects = document.objects()?.len();
        if context.flavour.specification() == Specification::Iso19005_3 {
            register_associated_files(context)?;
        }
        Ok(CosDocument {
            catalog: match root.cos_type() {
                CosType::Dictionary => root,
                _ => CosObject::empty(),
            },
            indirect_objects,
            is_linearized,
        })
    }

    fn entry(&self, key: &str) -> CosObject {
        self.catalog.key(key).unwrap_or_default()
    }

    fn last_id(&self, context: &ValidationContext) -> Option<String> {
        let is_part_1 = context.flavour.specification() == Specification::Iso19005_1;
        let trailer = if self.is_linearized && !is_part_1 {
            context.document.first_trailer()
        } else {
            context.document.last_trailer()
        };
        id_text(trailer.object())
    }

    fn requirements(&self) -> ModelResult<Value> {
        let requirements = self.entry("Requirements").direct_base();
        let Some(items) = requirements.as_array() else {
            return Ok(match requirements.cos_type() {
                CosType::Dictionary => requirements.name_key_string_value("S").into(),
                _ => Value::Null,
            });
        };
        let mut text = String::new();
        for item in items.items() {
            match item.cos_type() {
                CosType::Undefined => {
                    return Err(Error::runtime("Requirements refers to a missing object").into());
                }
                CosType::Dictionary => {
                    let name = item.name_key_string_value("S");
                    text.push_str(name.as_deref().unwrap_or("null"));
                    text.push(' ');
                }
                _ => {}
            }
        }
        Ok(text.into())
    }

    fn needs_rendering(&self) -> ModelResult<Value> {
        match self.catalog.known_key("NeedsRendering") {
            Some(true) => Ok(self.catalog.boolean_key("NeedsRendering").into()),
            Some(false) => Ok(false.into()),
            None => Err(Error::runtime("The document has no catalog").into()),
        }
    }

    fn embedded_files(&self, context: &ValidationContext) -> Links {
        if self.catalog.is_empty() {
            return Ok(Vec::new());
        }
        let Some(files) = context.pd_document.catalog().embedded_files() else {
            return Ok(Vec::new());
        };
        Ok(files
            .objects()?
            .iter()
            .filter(|file| file.cos_type().is_dictionary_based())
            .map(|file| Some(file_specification(&file.direct_base())))
            .collect())
    }

    fn indirect_objects(&self, context: &ValidationContext) -> Links {
        let objects = context.document.objects_map()?;
        Ok(objects
            .iter()
            .map(|(key, object)| {
                Some(Rc::new(CosIndirect {
                    key: *key,
                    object: object.clone(),
                }) as Object)
            })
            .collect())
    }
}

/// The bytes of all strings in the array `ID` as characters.
fn id_text(trailer: &CosObject) -> Option<String> {
    let id = trailer.key("ID")?.direct_base();
    let mut bytes = Vec::new();
    for item in id.as_array()?.items() {
        if let Some(string) = item.direct_base().as_string() {
            bytes.extend_from_slice(string.as_bytes());
        }
    }
    Some(decode_latin1(&bytes))
}

fn printed_id(trailer: &CosObject) -> ModelResult<Value> {
    let id = trailer.key("ID").unwrap_or_default();
    Ok(id.to_java_string()?.into())
}

impl ModelObject<ValidationContext> for CosDocument {
    fn object_type(&self) -> &'static str {
        COS_DOCUMENT
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        let document = &context.document;
        let header = document.header();
        let [byte_1, byte_2, byte_3, byte_4] = header.comment_bytes().map(i64::from);
        Ok(match name {
            "nrIndirects" => (self.indirect_objects as i64).into(),
            "headerOffset" => header.header_offset().into(),
            "header" => header.header().into(),
            "headerByte1" => byte_1.into(),
            "headerByte2" => byte_2.into(),
            "headerByte3" => byte_3.into(),
            "headerByte4" => byte_4.into(),
            "isOptionalContentPresent" => (!self.entry("OCProperties").is_empty()).into(),
            "postEOFDataSize" => i64::from(document.post_eof_data_size()).into(),
            "isLinearized" => self.is_linearized.into(),
            "firstPageID" => id_text(document.first_trailer().object()).into(),
            "lastID" => self.last_id(context).into(),
            "firstPageIDValue" => return printed_id(document.first_trailer().object()),
            "lastIDValue" => return printed_id(document.last_trailer().object()),
            "Marked" => {
                let mark_info = self.entry("MarkInfo");
                (mark_info.cos_type() == CosType::Dictionary)
                    .then(|| mark_info.boolean_key("Marked"))
                    .flatten()
                    .into()
            }
            "MarkInfo" => {
                if self.catalog.is_empty() {
                    return Ok(Value::Null);
                }
                self.entry("MarkInfo").to_java_string()?.into()
            }
            "Requirements" => return self.requirements(),
            "NeedsRendering" => return self.needs_rendering(),
            "containsEmbeddedFiles" => {
                let names = self.entry("Names");
                (names.cos_type() == CosType::Dictionary && knows_key(&names, "EmbeddedFiles"))
                    .into()
            }
            "containsInfo" => document
                .trailer()
                .info()
                .is_some_and(|info| !info.is_empty())
                .into(),
            "containsPieceInfo" => knows_key(&self.catalog, "PieceInfo").into(),
            _ => return unknown_property(COS_DOCUMENT, name),
        })
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "EmbeddedFiles" => self.embedded_files(context),
            "xref" => link(Rc::new(CosXRef)),
            "trailer" => link(Rc::new(CosTrailerObject(
                context.document.trailer().object().direct_base(),
            ))),
            "indirectObjects" => self.indirect_objects(context),
            "document" => link(document_object()),
            _ => unknown_link(COS_DOCUMENT, name),
        }
    }
}

struct CosTrailerObject(CosObject);

impl ModelObject<ValidationContext> for CosTrailerObject {
    fn object_type(&self) -> &'static str {
        "CosTrailer"
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "isEncrypted" => {
                let encrypt = self.0.key("Encrypt").unwrap_or_default();
                Ok((!encrypt.is_empty()).into())
            }
            _ => dictionary_property("CosTrailer", &self.0, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        let dictionary = |key| {
            let object = self.0.key(key).unwrap_or_default();
            (object.cos_type() == CosType::Dictionary).then_some(object)
        };
        match name {
            "Encrypt" => optional_link(dictionary("Encrypt").map(encryption_object)),
            "Info" => optional_link(dictionary("Info").map(|object| info(&object.direct_base()))),
            _ => dictionary_links("CosTrailer", &self.0, name),
        }
    }
}

struct CosXRef;

impl ModelObject<ValidationContext> for CosXRef {
    fn object_type(&self) -> &'static str {
        "CosXRef"
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        let document = &context.document;
        match name {
            "subsectionHeaderSpaceSeparated" => {
                Ok(document.is_subsection_header_space_separated().into())
            }
            "xrefEOLMarkersComplyPDFA" => Ok(document.is_xref_eol_markers_comply_pdfa().into()),
            _ => unknown_property("CosXRef", name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link("CosXRef", name)
    }
}
