// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/tools/EncryptionToolsRevision5_6.java
//! Password check and encryption key for revisions 5 and 6.

use aes::{Aes128, Aes256};
use cbc::cipher::{Block, BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use cbc::{Decryptor, Encryptor};
use sha2::{Digest, Sha256, Sha384, Sha512};

use super::aes_decrypt::BLOCK_SIZE;
use crate::{Error, Result};

/// Revision 6 hashes `U` and the password thousands of times. Intact strings
/// have 48 and at most 127 bytes.
const MAX_HASH_INPUT: usize = 4096;

pub(super) struct Revision6<'a> {
    pub(super) o: &'a [u8],
    pub(super) u: &'a [u8],
    pub(super) oe: Option<&'a [u8]>,
    pub(super) ue: Option<&'a [u8]>,
    pub(super) revision: i64,
}

impl Revision6<'_> {
    /// `getFileEncryptionKey`: `None` for a wrong password. The owner password
    /// is tried first.
    pub(super) fn file_encryption_key(&self, password: &[u8]) -> Result<Option<Vec<u8>>> {
        let is_user = if self.compute_hash(password, salt(self.o, 32)?, true)? == hash_value(self.o)
        {
            false
        } else if self.compute_hash(password, salt(self.u, 32)?, false)? == hash_value(self.u) {
            true
        } else {
            return Ok(None);
        };
        let (string, encrypted_key) = if is_user {
            (self.u, self.ue)
        } else {
            (self.o, self.oe)
        };
        let Some(encrypted_key) = encrypted_key else {
            return Ok(None);
        };
        let aes_key = self.compute_hash(password, salt(string, 40)?, !is_user)?;
        if !encrypted_key.len().is_multiple_of(BLOCK_SIZE) {
            return Ok(None);
        }
        let mut key = encrypted_key.to_vec();
        let (blocks, _) = Block::<Aes256>::slice_as_chunks_mut(&mut key);
        Decryptor::<Aes256>::new(&aes_key.into(), &[0; BLOCK_SIZE].into()).decrypt_blocks(blocks);
        Ok(Some(key))
    }

    /// `computeHash`
    fn compute_hash(&self, password: &[u8], salt: [u8; 8], is_owner: bool) -> Result<[u8; 32]> {
        // Java uses the whole string, not only the first 48 bytes
        let u = if is_owner { self.u } else { &[] };
        let hash = Sha256::new()
            .chain_update(password)
            .chain_update(salt)
            .chain_update(u);
        let first: [u8; 32] = hash.finalize().into();
        if self.revision <= 5 {
            return Ok(first);
        }
        if password.len() + u.len() > MAX_HASH_INPUT {
            return Err(Error::Limit("length of the password hash input"));
        }
        let mut k = first.to_vec();
        let mut round = 1;
        loop {
            let mut data = [password, &k, u].concat().repeat(64);
            let (key, iv) = (first_block(&k), first_block(&k[BLOCK_SIZE..]));
            let (blocks, _) = Block::<Aes128>::slice_as_chunks_mut(&mut data);
            Encryptor::<Aes128>::new(&key.into(), &iv.into()).encrypt_blocks(blocks);
            let remainder = first_block(&data).into_iter().map(u32::from).sum::<u32>() % 3;
            k = match remainder {
                0 => Sha256::digest(&data).to_vec(),
                1 => Sha384::digest(&data).to_vec(),
                _ => Sha512::digest(&data).to_vec(),
            };
            let last = data.last().copied().map_or(0, i32::from);
            if round >= 64 && last <= round - 32 {
                return Ok(hash_value(&k));
            }
            round += 1;
        }
    }
}

/// `getHashValueFromString`
fn hash_value(string: &[u8]) -> [u8; 32] {
    copy(string)
}

fn first_block(bytes: &[u8]) -> [u8; BLOCK_SIZE] {
    copy(bytes)
}

/// `getValSaltFromString` with offset 32, `getKeySaltFromString` with 40.
fn salt(string: &[u8], offset: usize) -> Result<[u8; 8]> {
    string
        .get(offset..)
        .map(copy)
        .ok_or_else(|| Error::runtime("Array index out of range"))
}

/// `Arrays.copyOf`: cuts or pads with zeros.
fn copy<const N: usize>(bytes: &[u8]) -> [u8; N] {
    let mut bytes = bytes.iter();
    std::array::from_fn(|_| bytes.next().copied().unwrap_or(0))
}
