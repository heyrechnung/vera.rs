// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/tools/RC4Encryption.java

use crate::{Error, Result};

#[derive(Clone)]
pub(super) struct Rc4 {
    state: [u8; 256],
    i: u8,
    j: u8,
}

impl Rc4 {
    pub(super) fn new(key: &[u8]) -> Result<Self> {
        if key.is_empty() {
            return Err(Error::runtime("/ by zero"));
        }
        let mut state = std::array::from_fn(|index| index as u8);
        let mut j = 0u8;
        for (i, key_byte) in (0..=255u8).zip(key.iter().cycle()) {
            j = j
                .wrapping_add(state[usize::from(i)])
                .wrapping_add(*key_byte);
            state.swap(i.into(), j.into());
        }
        Ok(Rc4 { state, i: 0, j: 0 })
    }

    /// `process(byte[])`
    pub(super) fn process(&mut self, data: &mut [u8]) {
        for byte in data {
            self.i = self.i.wrapping_add(1);
            let a = self.state[usize::from(self.i)];
            self.j = self.j.wrapping_add(a);
            let b = self.state[usize::from(self.j)];
            self.state.swap(self.i.into(), self.j.into());
            *byte ^= self.state[usize::from(a.wrapping_add(b))];
        }
    }
}
