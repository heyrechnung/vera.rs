// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/encryption/StandardSecurityHandler.java,
// io/Reader.java

use std::fmt;

use super::PdEncryption;
use super::aes_decrypt::{AesDecrypt, AesKey};
use super::rc4_decrypt::Rc4Decrypt;
use super::revision4::Revision4;
use super::revision5_6::Revision6;
use crate::cos::{CosDictionary, CosFilters, CosKey, CosObject, CosType, Name};
use crate::filter::BUFFER_SIZE;
use crate::source::{ByteSource, SeekableInput, SourceKind};
use crate::stream::ByteStream;
use crate::{Error, Result};

const ENCRYPTED_PDF: &str = "encrypted PDF with unknown or wrong password";

#[derive(Debug, Clone, Copy)]
enum Method {
    Rc4,
    AesV2,
    AesV3,
}

/// `StandardSecurityHandler` with a password that was accepted.
#[derive(Clone)]
pub struct SecurityHandler {
    encryption_key: Vec<u8>,
    method: Method,
}

impl SecurityHandler {
    /// `Reader.docCanBeDecrypted()`. `id` is the first string of `ID` in the
    /// trailer, no password means the empty one.
    ///
    /// Fails with [`Error::InvalidPassword`] for a wrong password, for another
    /// filter than `Standard` and if an entry is missing. Strings and key
    /// lengths that are too short are runtime errors.
    ///
    /// Java encodes the password as ISO-8859-1 up to revision 4 and with the
    /// platform charset for revisions 5 and 6. Here the caller encodes it.
    pub fn new(encrypt: &CosObject, id: Option<&[u8]>, password: Option<&[u8]>) -> Result<Self> {
        let encryption = PdEncryption::new(encrypt.direct_base());
        let invalid_password = || Error::InvalidPassword(ENCRYPTED_PDF.into());
        if encryption.filter().is_none_or(|name| name != "Standard") {
            return Err(invalid_password());
        }
        let encryption_key = authenticate_password(&encryption, id, password.unwrap_or_default())?
            .ok_or_else(invalid_password)?;
        // StmF and StrF are not evaluated
        let method = match encryption.standard_crypt_method() {
            Some(name) if encryption.v() >= 4 && name == "AESV2" => Method::AesV2,
            Some(name) if encryption.v() >= 4 && name == "AESV3" => Method::AesV3,
            _ => Method::Rc4,
        };
        Ok(SecurityHandler {
            encryption_key,
            method,
        })
    }

    /// `decryptString`. After an I/O error Java keeps the encrypted string.
    pub fn decrypt_string(&self, key: CosKey, bytes: &[u8]) -> Result<Vec<u8>> {
        let source = ByteSource::new(bytes.into(), SourceKind::Memory);
        let mut stream = self.decrypt_filter(key, Box::new(SeekableInput::new(source)))?;
        let mut decrypted = Vec::with_capacity(bytes.len());
        let mut chunk = [0; BUFFER_SIZE];
        while let Some(count) = stream.read(&mut chunk)? {
            decrypted.extend_from_slice(&chunk[..count]);
        }
        Ok(decrypted)
    }

    /// `decryptRequired`: false if a `Crypt` filter leaves the stream alone.
    pub fn decrypt_required(&self, dictionary: &CosDictionary) -> bool {
        let filters = CosFilters::new(&dictionary.key("Filter"));
        let params = dictionary.key("DecodeParms");
        let is_crypt = |name: &Option<Name>| name.as_ref().is_some_and(|name| *name == "Crypt");
        // the last one decides
        let Some(index) = filters.names().iter().rposition(is_crypt) else {
            return true;
        };
        match params.cos_type() {
            CosType::Null => false,
            CosType::Undefined => !params.is_empty(),
            // Identity is not recognized in an array: Java asks the array
            // instead of the item for `Name`
            CosType::Array => params
                .at(index)
                .is_some_and(|item| !item.is_empty() && item.cos_type() != CosType::Null),
            CosType::Dictionary | CosType::Stream => {
                index == 0
                    && params
                        .name_key("Name")
                        .is_none_or(|name| name != "Identity")
            }
            _ => true,
        }
    }

    /// Decrypts the raw bytes of the stream object `key` while they are read:
    /// damaged AES data delivers its intact part first and then fails with an
    /// I/O error.
    ///
    /// Fails with an I/O error if AES data has no complete initializing vector.
    /// Java notices that while it parses the object, which is missing then.
    pub fn decrypt_filter(
        &self,
        key: CosKey,
        input: Box<dyn ByteStream>,
    ) -> Result<Box<dyn ByteStream>> {
        let encryption_key = &self.encryption_key;
        let aes_key = match self.method {
            Method::Rc4 => return Ok(Box::new(Rc4Decrypt::new(input, key, encryption_key)?)),
            Method::AesV2 => AesKey::aes128(key, encryption_key),
            Method::AesV3 => AesKey::aes256(encryption_key),
        };
        Ok(Box::new(AesDecrypt::new(input, aes_key)?))
    }
}

impl fmt::Debug for SecurityHandler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecurityHandler")
            .field("method", &self.method)
            .finish_non_exhaustive()
    }
}

/// `authenticatePassword`: the encryption key, `None` for a wrong password.
fn authenticate_password(
    encryption: &PdEncryption,
    id: Option<&[u8]>,
    password: &[u8],
) -> Result<Option<Vec<u8>>> {
    let (Some(o), Some(p), Some(id), Some(revision), Some(u)) = (
        encryption.o(),
        encryption.p(),
        id,
        encryption.r(),
        encryption.u(),
    ) else {
        return Ok(None);
    };
    if revision <= 4 {
        let revision4 = Revision4 {
            o: &o,
            u: &u,
            p: p as i32,
            id,
            revision: revision as i32,
            metadata_is_encrypted: encryption.is_encrypt_metadata(),
            length: encryption.length(),
        };
        return revision4.authenticate_user_password(password);
    }
    let (oe, ue) = (encryption.oe(), encryption.ue());
    let revision6 = Revision6 {
        o: &o,
        u: &u,
        oe: oe.as_deref(),
        ue: ue.as_deref(),
        revision,
    };
    revision6.file_encryption_key(password)
}
