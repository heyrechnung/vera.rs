// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use crate::{Error, Result};

/// Bounds for untrusted input. Exceeding one is an [`Error::Limit`], never a
/// silent truncation.
///
/// The defaults of [`OpenOptions`](crate::OpenOptions) are
/// [`Limits::for_file_size`].
#[derive(Debug, Clone)]
pub struct Limits {
    /// Nesting of arrays and dictionaries, and of object loads.
    pub max_depth: usize,
    /// Depth of trees that consist of indirect objects: pages, name trees,
    /// structure elements, form fields.
    pub max_tree_depth: usize,
    /// References followed one behind the other while comparing or printing an
    /// object. With default settings JDK 11 overflows its stack above about
    /// 4000.
    pub max_reference_depth: usize,
    /// Forms, patterns and glyphs inside of each other.
    pub max_content_depth: usize,
    /// PDF files embedded in each other.
    pub max_embedded_depth: usize,
    /// Operands, and also nested calls, of a program in a font.
    pub max_font_stack: usize,
    pub max_xref_entries: usize,
    /// Bytes the tokenizer reads. A broken file can make veraPDF read the same
    /// bytes over and over again.
    pub max_read_bytes: u64,
    /// Decoded bytes of a single stream.
    pub max_stream_bytes: u64,
    /// Decoded bytes of all streams of a document together.
    pub max_total_bytes: u64,
    /// Estimated size of the objects, operators and decoded streams that are
    /// in memory at the same time.
    pub max_memory_bytes: u64,
    /// Small operations of about 50 ns: an operator of a page, font or function
    /// read, an object compared or validated. Slower ones count several times.
    pub max_steps: u64,
}

impl Limits {
    /// Bounds in proportion to the size of the file. Real files stay far below
    /// them.
    pub fn for_file_size(bytes: usize) -> Self {
        let bytes = bytes as u64;
        let scaled = |base: u64, factor: u64| base.saturating_add(bytes.saturating_mul(factor));
        Limits {
            max_depth: 256,
            max_tree_depth: 1000,
            max_reference_depth: 4096,
            max_content_depth: 100,
            max_embedded_depth: 16,
            max_font_stack: 1 << 18,
            max_xref_entries: usize::try_from(scaled(1 << 20, 1)).unwrap_or(usize::MAX),
            max_read_bytes: scaled(128 << 20, 32),
            max_stream_bytes: scaled(32 << 20, 32),
            max_total_bytes: scaled(128 << 20, 64),
            max_memory_bytes: scaled(512 << 20, 48),
            max_steps: scaled(4_000_000, 30),
        }
    }
}

impl Default for Limits {
    /// For a file of unknown size, up to 1 MB.
    fn default() -> Self {
        Limits::for_file_size(1 << 20)
    }
}

/// What a document has used of its [`Limits`]. Everything that belongs to the
/// document shares it, also the PDF files embedded in it.
#[derive(Debug, Default)]
pub struct Budget {
    limits: Limits,
    read_bytes: AtomicU64,
    decoded_bytes: AtomicU64,
    memory_bytes: AtomicU64,
    steps: AtomicU64,
    exceeded: OnceLock<&'static str>,
}

impl Budget {
    pub fn new(limits: Limits) -> Arc<Self> {
        Arc::new(Budget {
            limits,
            ..Self::default()
        })
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// The first limit that was reached. After that no result is reliable, even
    /// if the error got lost.
    pub fn exceeded(&self) -> Option<Error> {
        self.exceeded.get().map(|name| Error::Limit(name))
    }

    /// The error for a limit that the caller checks itself.
    pub fn limit(&self, name: &'static str) -> Error {
        Error::Limit(self.exceeded.get_or_init(|| name))
    }

    fn consume(&self, used: &AtomicU64, amount: u64, max: u64, name: &'static str) -> Result<()> {
        let before = used.fetch_add(amount, Ordering::Relaxed);
        if before.saturating_add(amount) > max {
            return Err(self.limit(name));
        }
        Ok(())
    }

    pub(crate) fn read(&self, bytes: u64) -> Result<()> {
        self.consume(
            &self.read_bytes,
            bytes,
            self.limits.max_read_bytes,
            "bytes read by the parser",
        )
    }

    pub(crate) fn decode(&self, bytes: u64) -> Result<()> {
        let max = self.limits.max_total_bytes;
        self.consume(
            &self.decoded_bytes,
            bytes,
            max,
            "decoded bytes per document",
        )
    }

    pub fn steps(&self, count: u64) -> Result<()> {
        self.consume(
            &self.steps,
            count,
            self.limits.max_steps,
            "processing steps",
        )
    }
}

/// A part of the memory budget. Gives it back when it is dropped.
#[derive(Debug, Default)]
pub struct Memory {
    budget: Arc<Budget>,
    bytes: AtomicU64,
}

impl Memory {
    pub fn new(budget: &Arc<Budget>) -> Self {
        Memory {
            budget: Arc::clone(budget),
            bytes: AtomicU64::new(0),
        }
    }

    /// Call it before the memory is used.
    pub fn add(&self, bytes: usize) -> Result<()> {
        let bytes = bytes as u64;
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
        let max = self.budget.limits.max_memory_bytes;
        self.budget
            .consume(&self.budget.memory_bytes, bytes, max, "memory")
    }

    /// Adds what is missing up to `bytes`, for a collection that shrinks and
    /// grows again.
    pub fn grow_to(&self, bytes: usize) -> Result<()> {
        let known = self.bytes.load(Ordering::Relaxed);
        let missing = (bytes as u64).saturating_sub(known);
        if missing == 0 {
            Ok(())
        } else {
            self.add(missing.max(known) as usize)
        }
    }

    /// Gives a part back, at most what was added.
    pub fn reduce(&self, bytes: usize) {
        let bytes = bytes as u64;
        let reduce = |known: u64| Some(known.saturating_sub(bytes));
        let known = self
            .bytes
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, reduce);
        let bytes = known.unwrap_or_default().min(bytes);
        let used = &self.budget.memory_bytes;
        used.fetch_sub(bytes, Ordering::Relaxed);
    }

    /// Gives everything back.
    pub fn release(&self) {
        let bytes = self.bytes.swap(0, Ordering::Relaxed);
        let used = &self.budget.memory_bytes;
        used.fetch_sub(bytes, Ordering::Relaxed);
    }

    pub fn budget(&self) -> &Arc<Budget> {
        &self.budget
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        self.release();
    }
}
