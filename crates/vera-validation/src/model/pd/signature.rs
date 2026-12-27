// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/pd/signature/{GFPDSignature, GFPDSigRef}.java,
// impl/external/GFPKCSDataObject.java

use std::rc::Rc;

use vera_parser::Error;
use vera_parser::cos::{CosKey, CosObject, CosType};
use vera_parser::parser::signature_byte_range;

use super::super::common::{knows_key, object_id, optional_link, unknown_link, unknown_property};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use super::object_property;
use crate::external::Pkcs7;
use crate::pd::signature::PdSignature;

const SIGNATURE: &str = "PDSignature";
const SIGNATURE_REFERENCE: &str = "PDSigRef";
const PKCS_DATA: &str = "PKCSDataObject";

/// `reference` is the key under which the form field names the signature.
pub(super) fn signature_object(
    signature: PdSignature,
    reference: Option<CosKey>,
    context: &ValidationContext,
) -> Object {
    Rc::new(Signature {
        signature,
        offset: reference.map_or(-1, |key| context.document.offset(key)),
    })
}

struct Signature {
    signature: PdSignature,
    offset: i64,
}

impl Signature {
    fn covers_document(&self, context: &ValidationContext) -> Result<bool, Error> {
        let expected = signature_byte_range(&context.document, self.offset)?;
        let actual = self
            .signature
            .byte_range()?
            .ok_or_else(|| Error::runtime("The signature has no ByteRange"))?
            .map(i64::from);
        let [start, middle, end, length] = expected.byte_range;
        let [actual_start, actual_middle, actual_end, actual_length] = actual;
        if [actual_start, actual_middle, actual_end] != [start, middle, end] {
            return Ok(false);
        }
        Ok(if expected.is_stream_end {
            actual_length == length
        } else {
            actual_length >= length - expected.floating_bytes && actual_length <= length
        })
    }
}

impl ModelObject<ValidationContext> for Signature {
    fn object_type(&self) -> &'static str {
        SIGNATURE
    }

    fn id(&self) -> Option<String> {
        object_id(self.signature.object(), SIGNATURE)
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "doesByteRangeCoverEntireDocument" => match self.covers_document(context) {
                Ok(covers) => Ok(covers.into()),
                Err(error) if error.is_io() => Ok(false.into()),
                Err(error) => Err(error.into()),
            },
            _ => object_property(SIGNATURE, self.signature.object(), name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "Contents" => {
                let contents = self.signature.contents().unwrap_or_default();
                let data = contents
                    .as_string()
                    .map(|string| Pkcs7::new(string.as_bytes()));
                optional_link(
                    data.transpose()?
                        .map(|data| Rc::new(PkcsData(data)) as Object),
                )
            }
            "Reference" => Ok(self
                .signature
                .reference()
                .iter()
                .filter(|item| item.cos_type() == CosType::Dictionary)
                .map(|item| Some(Rc::new(SignatureReference(item.direct_base())) as Object))
                .collect()),
            _ => unknown_link(SIGNATURE, name),
        }
    }
}

/// Unlike the other types it has no ID.
struct SignatureReference(CosObject);

impl ModelObject<ValidationContext> for SignatureReference {
    fn object_type(&self) -> &'static str {
        SIGNATURE_REFERENCE
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "permsContainDocMDP" => {
                let perms = context.pd_document.catalog().object().key("Perms");
                let perms = perms.unwrap_or_default();
                let is_dictionary = perms.cos_type() == CosType::Dictionary;
                Ok((is_dictionary && knows_key(&perms, "DocMDP")).into())
            }
            _ => object_property(SIGNATURE_REFERENCE, &self.0, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(SIGNATURE_REFERENCE, name)
    }
}

struct PkcsData(Pkcs7);

impl ModelObject<ValidationContext> for PkcsData {
    fn object_type(&self) -> &'static str {
        PKCS_DATA
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "SignerInfoCount" => Ok((self.0.signer_infos_length as i64).into()),
            "signingCertificatePresent" => Ok(self.0.has_certificates.into()),
            _ => unknown_property(PKCS_DATA, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(PKCS_DATA, name)
    }
}
