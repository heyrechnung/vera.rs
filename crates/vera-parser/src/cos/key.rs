// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/COSKey.java

use std::cmp::Ordering;
use std::fmt;

use crate::java::JavaHash;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CosKey {
    pub number: i32,
    pub generation: i32,
}

impl CosKey {
    pub fn new(number: i32, generation: i32) -> Self {
        CosKey { number, generation }
    }
}

impl fmt::Display for CosKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} obj", self.number, self.generation)
    }
}

impl JavaHash for CosKey {
    fn java_hash(&self) -> i32 {
        self.number.wrapping_mul(31).wrapping_add(self.generation)
    }

    fn java_compare(&self, other: &Self) -> Ordering {
        self.cmp(other)
    }
}
