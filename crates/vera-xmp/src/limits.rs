// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Limits of the port. Reaching one returns [`XmpError::Limit`](crate::XmpError::Limit). The original has no such limits
//! and runs until its stack or its heap is exhausted.
//!
//! There is no limit for entity expansion: a document type declaration is an error, so the
//! only references are the five predefined ones and character references, each a single
//! character.

#[derive(Debug, Clone, Copy)]
pub struct XmpLimits {
    /// Nesting depth of XML elements. The original overflows its stack between 3,000 and
    /// 10,000.
    pub max_depth: usize,
    /// Number of elements, attributes, texts and processing instructions in one packet.
    pub max_nodes: usize,
    /// Total length of the property names and type names in one packet. Each of them repeats
    /// the prefix or the namespace, which can be much longer than the element that uses it.
    pub max_name_bytes: usize,
}

impl Default for XmpLimits {
    fn default() -> Self {
        XmpLimits {
            max_depth: 1_000,
            max_nodes: 250_000,
            max_name_bytes: 20_000_000,
        }
    }
}
