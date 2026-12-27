// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/COSIndirect.java

use std::collections::HashSet;
use std::fmt;
use std::sync::{Arc, Weak};

use super::{CosKey, CosObject, CosValue};
use crate::Error;
use crate::limits::{Budget, Memory};

/// Loads indirect objects. Implemented by the document.
///
/// Getters on [`CosObject`] cannot fail: where Java throws a runtime exception
/// while resolving a reference, the resolver records the first error through
/// [`ObjectResolver::fail`] and returns an empty object. Whoever drives the
/// document checks for a recorded error and gives up the whole result.
pub trait ObjectResolver: Send + Sync {
    fn object(&self, key: CosKey) -> CosObject;
    fn fail(&self, error: Error);
    fn budget(&self) -> &Arc<Budget>;
}

/// A reference `n g R`.
#[derive(Clone)]
pub struct CosIndirect {
    pub(crate) key: CosKey,
    pub(crate) resolver: Weak<dyn ObjectResolver>,
}

impl CosIndirect {
    pub fn new(key: CosKey, resolver: Weak<dyn ObjectResolver>) -> Self {
        CosIndirect { key, resolver }
    }

    pub fn key(&self) -> CosKey {
        self.key
    }

    /// Memory from the budget of the document, unless that is gone.
    pub(super) fn memory(&self) -> Option<Memory> {
        Some(Memory::new(self.resolver.upgrade()?.budget()))
    }

    /// `getDirect()`: follows chains of references. The result is never a
    /// reference, it is empty if the object is missing or the document is
    /// gone.
    pub fn direct(&self) -> CosObject {
        let mut object = self.child_object();
        let mut visited = HashSet::new();
        while let CosValue::Indirect(next) = &object.value {
            if visited.is_empty() {
                visited.insert(self.key);
            }
            if !visited.insert(next.key) {
                if let Some(resolver) = self.resolver.upgrade() {
                    resolver.fail(Error::runtime(format!(
                        "Loop in indirect references starting from indirect object {}",
                        self.key
                    )));
                }
                return CosObject::default();
            }
            object = next.child_object();
        }
        object
    }

    fn child_object(&self) -> CosObject {
        self.resolver
            .upgrade()
            .map(|resolver| resolver.object(self.key))
            .unwrap_or_default()
    }
}

impl fmt::Debug for CosIndirect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} R", self.key.number, self.key.generation)
    }
}
