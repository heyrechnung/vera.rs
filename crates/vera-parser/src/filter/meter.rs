// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>

use std::sync::Arc;

use crate::Result;
use crate::limits::Budget;

/// Counts the output of one decoder.
#[derive(Debug)]
pub struct OutputMeter {
    budget: Arc<Budget>,
    used: u64,
}

impl OutputMeter {
    pub fn new(budget: &Arc<Budget>) -> Self {
        OutputMeter {
            budget: Arc::clone(budget),
            used: 0,
        }
    }

    pub fn add(&mut self, bytes: usize) -> Result<()> {
        self.used = self.used.saturating_add(bytes as u64);
        if self.used > self.budget.limits().max_stream_bytes {
            return Err(self.budget.limit("decoded bytes per stream"));
        }
        self.budget.decode(bytes as u64)
    }

    /// Starts a new pass over the stream. The budget of the document is not
    /// refunded.
    pub fn restart(&mut self) {
        self.used = 0;
    }
}
