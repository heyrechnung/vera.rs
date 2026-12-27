// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/tools/EncryptionToolsRevision4.java
//! Password check and encryption key for revisions 2 to 4.

use md5::{Digest, Md5};

use super::rc4::Rc4;
use crate::{Error, Result};

const PADDED_PASSWORD_LENGTH: usize = 32;
const REPEATS_MD5: usize = 50;
const REPEATS_RC4: u8 = 19;
const U_LENGTH: usize = 16;
/// Java accepts any length and pads the hash with zeros up to it.
const MAX_KEY_LENGTH: usize = 4096;
const DEFAULT_PADDING_STRING: [u8; PADDED_PASSWORD_LENGTH] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08,
    0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

pub(super) struct Revision4<'a> {
    pub(super) o: &'a [u8],
    pub(super) u: &'a [u8],
    pub(super) p: i32,
    pub(super) id: &'a [u8],
    pub(super) revision: i32,
    pub(super) metadata_is_encrypted: bool,
    /// In bits.
    pub(super) length: i32,
}

impl Revision4<'_> {
    /// `authenticateUserPassword`: the encryption key, `None` for a wrong
    /// password. The owner password is not accepted.
    pub(super) fn authenticate_user_password(&self, password: &[u8]) -> Result<Option<Vec<u8>>> {
        let key = self.compute_encryption_key(password)?;
        let computed = self.compute_u_value(&key)?;
        let matches = if self.revision >= 3 {
            copy_of(self.u, U_LENGTH) == computed
        } else {
            self.u == computed
        };
        Ok(matches.then_some(key))
    }

    fn compute_encryption_key(&self, password: &[u8]) -> Result<Vec<u8>> {
        let length =
            usize::try_from(self.length / 8).map_err(|_| Error::runtime("Negative array size"))?;
        if length > MAX_KEY_LENGTH {
            return Err(Error::Limit("length of the encryption key"));
        }
        let mut md5 = Md5::new()
            .chain_update(padded_password(password))
            .chain_update(self.o)
            .chain_update(self.p.to_le_bytes())
            .chain_update(self.id);
        if self.revision >= 4 && !self.metadata_is_encrypted {
            md5.update([0xFF; 4]);
        }
        let mut key = copy_of(&md5.finalize(), length);
        if self.revision >= 3 {
            for _ in 0..REPEATS_MD5 {
                key = copy_of(&Md5::digest(&key), length);
            }
        }
        Ok(key)
    }

    fn compute_u_value(&self, key: &[u8]) -> Result<Vec<u8>> {
        if self.revision == 2 {
            let mut value = DEFAULT_PADDING_STRING.to_vec();
            Rc4::new(key)?.process(&mut value);
            return Ok(value);
        }
        let hash = Md5::new()
            .chain_update(DEFAULT_PADDING_STRING)
            .chain_update(self.id);
        let mut value = hash.finalize().to_vec();
        for counter in 0..=REPEATS_RC4 {
            let modified: Vec<u8> = key.iter().map(|byte| byte ^ counter).collect();
            Rc4::new(&modified)?.process(&mut value);
        }
        Ok(value)
    }
}

fn padded_password(password: &[u8]) -> [u8; PADDED_PASSWORD_LENGTH] {
    let mut bytes = password.iter().chain(&DEFAULT_PADDING_STRING);
    std::array::from_fn(|_| bytes.next().copied().unwrap_or(0))
}

/// `Arrays.copyOf`: cuts or pads with zeros.
fn copy_of(bytes: &[u8], length: usize) -> Vec<u8> {
    let mut copy = bytes[..bytes.len().min(length)].to_vec();
    copy.resize(length, 0);
    copy
}
