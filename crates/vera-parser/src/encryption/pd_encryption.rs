// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/encryption/PDEncryption.java,
// pd/encryption/PDCryptFilter.java

use crate::cos::{CosObject, CosType, Name};

const DEFAULT_LENGTH: i32 = 40;
const DEFAULT_V4_LENGTH: i32 = 128;
const DEFAULT_V5_LENGTH: i32 = 256;

/// The value of `Encrypt` in the trailer.
#[derive(Debug, Clone)]
pub struct PdEncryption {
    object: CosObject,
}

impl PdEncryption {
    pub fn new(object: CosObject) -> Self {
        PdEncryption { object }
    }

    pub fn filter(&self) -> Option<Name> {
        self.object.name_key("Filter")
    }

    pub fn v(&self) -> i32 {
        self.object.integer_key("V").map_or(0, |v| v as i32)
    }

    /// `getLength()`: length of the encryption key in bits. The dictionary is
    /// ignored where `V` determines the length.
    pub fn length(&self) -> i32 {
        match self.v() {
            1 => DEFAULT_LENGTH,
            4 => DEFAULT_V4_LENGTH,
            5 => DEFAULT_V5_LENGTH,
            _ => self
                .object
                .integer_key("Length")
                .map_or(DEFAULT_LENGTH, |length| length as i32),
        }
    }

    pub fn r(&self) -> Option<i64> {
        self.object.integer_key("R")
    }

    pub fn p(&self) -> Option<i64> {
        self.object.integer_key("P")
    }

    pub fn o(&self) -> Option<Vec<u8>> {
        self.string_bytes("O")
    }

    pub fn u(&self) -> Option<Vec<u8>> {
        self.string_bytes("U")
    }

    pub fn oe(&self) -> Option<Vec<u8>> {
        self.string_bytes("OE")
    }

    pub fn ue(&self) -> Option<Vec<u8>> {
        self.string_bytes("UE")
    }

    pub fn is_encrypt_metadata(&self) -> bool {
        self.object.boolean_key("EncryptMetadata").unwrap_or(true)
    }

    /// `getStandardCryptFilter().getMethod()`: `None` without the crypt filter
    /// `StdCF`. `CF` has to be a direct dictionary.
    pub fn standard_crypt_method(&self) -> Option<Name> {
        let crypt_filters = self.object.key("CF")?;
        if crypt_filters.is_indirect() || crypt_filters.cos_type() != CosType::Dictionary {
            return None;
        }
        crypt_filters.key("StdCF")?.name_key("CFM")
    }

    fn string_bytes(&self, key: &str) -> Option<Vec<u8>> {
        let value = self.object.key(key)?.direct_base();
        value.as_string().map(|string| string.as_bytes().to_vec())
    }
}
