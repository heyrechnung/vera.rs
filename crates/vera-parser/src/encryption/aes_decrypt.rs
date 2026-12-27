// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/filters/COSFilterAESDecryptionDefault.java

use aes::{Aes128, Aes256};
use cbc::Decryptor;
use cbc::cipher::{Block, BlockModeDecrypt, KeyIvInit};
use md5::{Digest, Md5};

use super::rc4_decrypt::object_key_digest;
use crate::cos::CosKey;
use crate::filter::{BUFFER_SIZE, FilterBuffer, InFilter};
use crate::stream::ByteStream;
use crate::{Error, Result};

pub(super) const BLOCK_SIZE: usize = 16;
const SALT_BYTES: &[u8] = b"sAlT";

#[derive(Clone, Copy)]
pub(super) enum AesKey {
    Aes128([u8; 16]),
    Aes256([u8; 32]),
}

impl AesKey {
    /// `prepareInitAES128`
    pub(super) fn aes128(key: CosKey, encryption_key: &[u8]) -> Self {
        let hash = Md5::new()
            .chain_update(encryption_key)
            .chain_update(object_key_digest(key))
            .chain_update(SALT_BYTES)
            .finalize();
        AesKey::Aes128(hash.into())
    }

    /// `prepareInitAES256`
    pub(super) fn aes256(encryption_key: &[u8]) -> Self {
        let mut key = [0; 32];
        for (target, byte) in key.iter_mut().zip(encryption_key) {
            *target = *byte;
        }
        AesKey::Aes256(key)
    }
}

enum CbcDecryptor {
    Aes128(Decryptor<Aes128>),
    Aes256(Decryptor<Aes256>),
}

impl CbcDecryptor {
    fn new(key: &AesKey, iv: &[u8; BLOCK_SIZE]) -> Self {
        match key {
            AesKey::Aes128(key) => CbcDecryptor::Aes128(Decryptor::new(key.into(), iv.into())),
            AesKey::Aes256(key) => CbcDecryptor::Aes256(Decryptor::new(key.into(), iv.into())),
        }
    }

    /// Decrypts in place. The length of `data` is a multiple of the block size.
    fn decrypt(&mut self, data: &mut [u8]) {
        let (blocks, _) = Block::<Aes128>::slice_as_chunks_mut(data);
        match self {
            CbcDecryptor::Aes128(cipher) => cipher.decrypt_blocks(blocks),
            CbcDecryptor::Aes256(cipher) => cipher.decrypt_blocks(blocks),
        }
    }
}

/// `Cipher` of the JDK with `AES/CBC/PKCS5Padding`. When it hands out which
/// bytes is visible, because bytes before a padding error are delivered.
struct PaddedCipher {
    cbc: CbcDecryptor,
    pending: Vec<u8>,
}

impl PaddedCipher {
    /// `update`: at least one whole block stays pending for `do_final`.
    fn update(&mut self, data: &[u8]) -> Vec<u8> {
        self.pending.extend_from_slice(data);
        let ready = self.pending.len().saturating_sub(BLOCK_SIZE) / BLOCK_SIZE * BLOCK_SIZE;
        let rest = self.pending.split_off(ready);
        let mut decrypted = std::mem::replace(&mut self.pending, rest);
        self.cbc.decrypt(&mut decrypted);
        decrypted
    }

    fn do_final(&mut self) -> Result<Vec<u8>> {
        let mut decrypted = std::mem::take(&mut self.pending);
        if decrypted.is_empty() {
            return Ok(decrypted);
        }
        if !decrypted.len().is_multiple_of(BLOCK_SIZE) {
            return Err(cannot_decrypt());
        }
        self.cbc.decrypt(&mut decrypted);
        let padding = decrypted.last().copied().unwrap_or(0);
        let length = decrypted
            .len()
            .checked_sub(padding.into())
            .filter(|_| (1..=BLOCK_SIZE).contains(&padding.into()))
            .filter(|&length| decrypted[length..].iter().all(|&byte| byte == padding))
            .ok_or_else(cannot_decrypt)?;
        decrypted.truncate(length);
        Ok(decrypted)
    }
}

fn cannot_decrypt() -> Error {
    Error::io("Can't decrypt AES data.")
}

pub(super) struct AesDecrypt {
    input: Box<dyn ByteStream>,
    buffer: FilterBuffer,
    key: AesKey,
    initializing_vector: [u8; BLOCK_SIZE],
    cipher: PaddedCipher,
    is_decrypt_finished: bool,
    decrypted: Vec<u8>,
    position: usize,
}

impl AesDecrypt {
    /// Fails if `input` is shorter than the initializing vector.
    ///
    /// Java skips the vector twice if the filter is read before a `reset()`.
    /// `COSStream` always resets it, so this starts in the state after one.
    pub(super) fn new(mut input: Box<dyn ByteStream>, key: AesKey) -> Result<Self> {
        let mut iv = [0; BLOCK_SIZE];
        if input.read(&mut iv)? != Some(BLOCK_SIZE) {
            return Err(Error::io(
                "Can't initialize AES cipher: AES initializing vector is not fully read.",
            ));
        }
        Ok(AesDecrypt {
            input,
            buffer: FilterBuffer::new(),
            key,
            initializing_vector: iv,
            cipher: PaddedCipher {
                cbc: CbcDecryptor::new(&key, &iv),
                pending: Vec::new(),
            },
            is_decrypt_finished: false,
            decrypted: Vec::new(),
            position: 0,
        })
    }

    /// `readFromDecryptedBytes`
    fn take_decrypted(&mut self, buffer: &mut [u8]) -> Option<usize> {
        let rest = self
            .decrypted
            .get(self.position..)
            .filter(|rest| !rest.is_empty())?;
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        self.position += count;
        Some(count)
    }
}

impl InFilter for AesDecrypt {
    /// Yields zero bytes while the cipher holds everything back, and once at
    /// the end if the last block consists of padding only.
    fn decode(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        let count = self.take_decrypted(buffer);
        if count.is_some() || self.is_decrypt_finished {
            return Ok(count);
        }
        if self.buffer.size() <= 0 && self.buffer.feed(self.input.as_mut())?.is_none() {
            // stays set after a failure, the next read reports the end
            self.is_decrypt_finished = true;
            self.decrypted = self.cipher.do_final()?;
        } else {
            let encrypted = self.buffer.pop_array(BUFFER_SIZE)?.unwrap_or_default();
            self.decrypted = self.cipher.update(encrypted);
        }
        self.position = 0;
        Ok(Some(self.take_decrypted(buffer).unwrap_or(0)))
    }

    fn restart(&mut self) -> Result<()> {
        self.cipher = PaddedCipher {
            cbc: CbcDecryptor::new(&self.key, &self.initializing_vector),
            pending: Vec::new(),
        };
        self.is_decrypt_finished = false;
        self.decrypted.clear();
        self.position = 0;
        self.input.reset()?;
        self.buffer.clear();
        self.input.skip(BLOCK_SIZE)?;
        Ok(())
    }
}
