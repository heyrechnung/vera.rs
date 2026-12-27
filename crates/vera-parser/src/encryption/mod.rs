// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/encryption
//! Decryption with the standard security handler.

mod aes_decrypt;
mod pd_encryption;
mod rc4;
mod rc4_decrypt;
mod revision4;
mod revision5_6;
mod security_handler;

pub use pd_encryption::PdEncryption;
pub use security_handler::SecurityHandler;
