// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/filters/COSFilterRC4DecryptionDefault.java

use md5::{Digest, Md5};

use super::rc4::Rc4;
use crate::Result;
use crate::cos::CosKey;
use crate::filter::{FilterBuffer, InFilter};
use crate::stream::ByteStream;

const MAXIMAL_KEY_LENGTH: usize = 16;

/// `getObjectKeyDigest`
pub(super) fn object_key_digest(key: CosKey) -> [u8; 5] {
    let number = key.number.to_le_bytes();
    let generation = key.generation.to_le_bytes();
    [
        number[0],
        number[1],
        number[2],
        generation[0],
        generation[1],
    ]
}

pub(super) struct Rc4Decrypt {
    input: Box<dyn ByteStream>,
    buffer: FilterBuffer,
    initial: Rc4,
    current: Rc4,
}

impl Rc4Decrypt {
    pub(super) fn new(
        input: Box<dyn ByteStream>,
        key: CosKey,
        encryption_key: &[u8],
    ) -> Result<Self> {
        let digest = object_key_digest(key);
        let hash = Md5::new()
            .chain_update(encryption_key)
            .chain_update(digest)
            .finalize();
        let length = MAXIMAL_KEY_LENGTH.min(encryption_key.len() + digest.len());
        let initial = Rc4::new(&hash[..length])?;
        Ok(Rc4Decrypt {
            input,
            buffer: FilterBuffer::new(),
            current: initial.clone(),
            initial,
        })
    }
}

impl InFilter for Rc4Decrypt {
    fn decode(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        if buffer.is_empty() {
            return Ok(Some(0));
        }
        let mut filled = 0;
        while filled < buffer.len() {
            if self.buffer.size() == 0 && self.buffer.feed(self.input.as_mut())?.is_none() {
                break;
            }
            let Some(encrypted) = self.buffer.pop_array(buffer.len() - filled)? else {
                break;
            };
            let target = &mut buffer[filled..filled + encrypted.len()];
            target.copy_from_slice(encrypted);
            self.current.process(target);
            filled += target.len();
        }
        Ok((filled > 0).then_some(filled))
    }

    fn decode_array(&mut self, buffer: &mut [u8]) -> Result<Option<usize>> {
        self.decode(buffer)
    }

    fn restart(&mut self) -> Result<()> {
        self.current = self.initial.clone();
        self.input.reset()?;
        self.buffer.clear();
        Ok(())
    }
}
