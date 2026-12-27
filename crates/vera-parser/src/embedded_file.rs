// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//! Embedded files of a document (ISO 32000-1, 7.7.4 and 7.11).

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use zlib_rs::{Inflate, InflateFlush, Status};

use crate::cos::{
    CosDictionary, CosFilters, CosKey, CosObject, CosStream, CosValue, FilterFlags, Name,
};
use crate::filter::{BUFFER_SIZE, OutputMeter};
use crate::limits::Memory;
use crate::{Document, Error, Result};

/// Keys of the names in a file specification and of the streams in its `EF`
/// dictionary, the preferred one first.
const FILE_KEYS: [&str; 5] = ["UF", "F", "Unix", "Mac", "DOS"];

const KNOWN_FILTERS: [&str; 6] = [
    "ASCIIHexDecode",
    "ASCII85Decode",
    "Crypt",
    "FlateDecode",
    "LZWDecode",
    "RunLengthDecode",
];

/// Reads in a row that deliver nothing before a stream counts as endless.
const MAX_ZERO_READS: usize = 100;

/// A file specification with an embedded file.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct EmbeddedFile {
    /// Object key of the embedded file stream.
    pub key: CosKey,
    /// `UF`, else `F`, else a platform-specific name, else the key in the name
    /// tree.
    pub name: Option<String>,
    pub description: Option<String>,
    /// `AFRelationship`, for example `Alternative`.
    pub relationship: Option<String>,
    pub mime_type: Option<String>,
    /// Decoded size as the file declares it. It can be wrong.
    pub size: Option<u64>,
    /// All streams in `EF`. Usually `UF` and `F` share one.
    pub(crate) streams: Vec<CosKey>,
}

impl Document {
    /// Files in the name tree `EmbeddedFiles`, then those that only the `AF`
    /// array of the catalog lists. Two file specifications with the same name
    /// and stream give one entry.
    pub fn embedded_files(&self) -> Result<Vec<EmbeddedFile>> {
        let root = self.direct(&self.trailer().root().unwrap_or_default())?;
        let Some(catalog) = root.as_dictionary() else {
            return Err(Error::io("The document has no catalog"));
        };
        let mut collector = Collector::new(self);
        let names = self.direct(&catalog.key("Names"))?;
        if let Some(names) = names.as_dictionary() {
            collector.add_name_tree(names.key("EmbeddedFiles"))?;
        }
        let associated_files = self.direct(&catalog.key("AF"))?;
        if let Some(associated_files) = associated_files.as_array() {
            for item in associated_files.items() {
                collector.add_file_specification(item, &CosObject::empty())?;
            }
        }
        Ok(collector.files)
    }

    /// The decoded content of the embedded file stream `key`.
    ///
    /// Damaged data is an error if `FlateDecode` without a predictor is the
    /// only filter. Other filters decode like veraPDF, which can shorten
    /// damaged data without an error.
    pub fn embedded_file_data(&self, key: CosKey) -> Result<Vec<u8>> {
        let object = self.object(key)?;
        let Some(stream) = object.as_stream() else {
            return Err(Error::io(format!("Object {key} is not a stream")));
        };
        let mut direct = |object: &CosObject| self.direct(object);
        // `data_with` hands out the raw bytes if it cannot decode them
        let filters = stream.direct_filters(&mut direct)?;
        let steps =
            CosFilters::new(&filters.key("Filter")).decode_steps(&filters.key("DecodeParms"))?;
        if let [step] = &steps[..]
            && step
                .name
                .as_ref()
                .is_some_and(|name| *name == "FlateDecode")
        {
            let predictor = self.direct(&step.params.key("Predictor"))?;
            if matches!(predictor.value(), CosValue::Empty | CosValue::Integer(1)) {
                return inflate(stream);
            }
        }
        for step in steps {
            let name = step.name.map(|name| name.value()).unwrap_or_default();
            if !KNOWN_FILTERS.contains(&name.as_str()) {
                return Err(Error::io(format!("Unsupported filter {name:?}")));
            }
        }

        let max_bytes = self.limits().max_stream_bytes;
        let mut input = stream.data_with(FilterFlags::Decode, &mut direct)?;
        let memory = Memory::new(stream.budget());
        let mut data = Vec::new();
        let mut chunk = [0; BUFFER_SIZE];
        let mut zero_reads = 0;
        while let Some(count) = input.read(&mut chunk)? {
            zero_reads = if count == 0 { zero_reads + 1 } else { 0 };
            if zero_reads > MAX_ZERO_READS {
                return Err(Error::io("The embedded file stream does not end"));
            }
            memory.add(2 * count)?;
            data.extend_from_slice(&chunk[..count]);
            if data.len() as u64 > max_bytes {
                return Err(Error::Limit("decoded bytes per stream"));
            }
        }
        Ok(data)
    }
}

fn inflate(stream: &CosStream) -> Result<Vec<u8>> {
    const MAX_WINDOW_BITS: u8 = 15;
    let source = stream.raw_source()?;
    let mut input = source.as_slice();
    let mut meter = OutputMeter::new(stream.budget());
    let mut inflate = Inflate::new(true, MAX_WINDOW_BITS);
    let mut data = Vec::new();
    let mut chunk = [0; BUFFER_SIZE];
    loop {
        let (consumed, produced) = (inflate.total_in(), inflate.total_out());
        let status = inflate
            .decompress(input, &mut chunk, InflateFlush::NoFlush)
            .map_err(|error| Error::io(format!("Damaged Flate data: {}", error.as_str())))?;
        let consumed = (inflate.total_in() - consumed) as usize;
        let produced = (inflate.total_out() - produced) as usize;
        meter.add(produced)?;
        data.extend_from_slice(&chunk[..produced]);
        input = &input[consumed..];
        if status == Status::StreamEnd {
            return Ok(data);
        }
        if consumed == 0 && produced == 0 {
            return Err(Error::io("Damaged Flate data: the end is missing"));
        }
    }
}

struct Collector<'a> {
    document: &'a Document,
    files: Vec<EmbeddedFile>,
    index: HashMap<(CosKey, Option<String>), usize>,
    /// Tree nodes, arrays and file specifications that were read.
    visited: HashSet<CosKey>,
    text_memory: Memory,
}

impl<'a> Collector<'a> {
    fn new(document: &'a Document) -> Self {
        Collector {
            document,
            files: Vec::new(),
            index: HashMap::new(),
            visited: HashSet::new(),
            text_memory: Memory::new(document.budget()),
        }
    }

    /// The target of `object`. Empty if it was visited before, so cycles end
    /// and shared parts are read once.
    fn visit(&mut self, object: &CosObject) -> Result<CosObject> {
        match object.reference_key() {
            Some(key) if !self.visited.insert(key) => Ok(CosObject::empty()),
            _ => self.document.direct(object),
        }
    }

    fn add_name_tree(&mut self, root: CosObject) -> Result<()> {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            let node = self.visit(&node)?;
            let Some(node) = node.as_dictionary() else {
                continue;
            };
            let names = self.visit(&node.key("Names"))?;
            if let Some(names) = names.as_array() {
                for entry in names.items().chunks_exact(2) {
                    self.add_file_specification(&entry[1], &entry[0])?;
                }
            }
            let kids = self.visit(&node.key("Kids"))?;
            if let Some(kids) = kids.as_array() {
                pending.extend(kids.items().iter().rev().cloned());
            }
        }
        Ok(())
    }

    fn add_file_specification(&mut self, object: &CosObject, tree_key: &CosObject) -> Result<()> {
        let specification = self.visit(object)?;
        let Some(specification) = specification.as_dictionary() else {
            return Ok(());
        };
        let embedded = self.document.direct(&specification.key("EF"))?;
        let Some(embedded) = embedded.as_dictionary() else {
            return Ok(());
        };
        let mut streams = Vec::new();
        let mut first_stream = None;
        for name in FILE_KEYS {
            let object = self.document.direct(&embedded.key(name))?;
            let Some(key) = object.object_key().filter(|_| object.as_stream().is_some()) else {
                continue;
            };
            if !streams.contains(&key) {
                streams.push(key);
            }
            first_stream.get_or_insert((key, object));
        }
        let Some((key, stream)) = first_stream else {
            return Ok(());
        };
        let dictionary = stream.as_dictionary().cloned().unwrap_or_default();

        let mut name = None;
        for key in FILE_KEYS {
            if name.is_none() {
                name = self.text(&specification.key(key))?;
            }
        }
        if name.is_none() {
            name = self.text(tree_key)?;
        }
        let file = EmbeddedFile {
            key,
            name,
            description: self.text(&specification.key("Desc"))?,
            relationship: self.name(&specification.key("AFRelationship"))?,
            mime_type: self.name(&dictionary.key("Subtype"))?,
            size: self.declared_size(&dictionary)?,
            streams,
        };
        self.add(file);
        Ok(())
    }

    fn add(&mut self, file: EmbeddedFile) {
        match self.index.entry((file.key, file.name.clone())) {
            Entry::Vacant(entry) => {
                entry.insert(self.files.len());
                self.files.push(file);
            }
            Entry::Occupied(entry) => {
                let first = &mut self.files[*entry.get()];
                first.description = first.description.take().or(file.description);
                first.relationship = first.relationship.take().or(file.relationship);
                for stream in file.streams {
                    if !first.streams.contains(&stream) {
                        first.streams.push(stream);
                    }
                }
            }
        }
    }

    fn text(&mut self, object: &CosObject) -> Result<Option<String>> {
        let object = self.document.direct(object)?;
        let Some(string) = object.as_string() else {
            return Ok(None);
        };
        self.count_text(string.as_bytes())?;
        Ok(Some(string.string()))
    }

    fn name(&mut self, object: &CosObject) -> Result<Option<String>> {
        let object = self.document.direct(object)?;
        let Some(name) = object.as_name() else {
            return Ok(None);
        };
        self.count_text(name.as_bytes())?;
        Ok(Some(Name::unicode_value(name)))
    }

    /// Many entries can refer to the same long string.
    fn count_text(&mut self, bytes: &[u8]) -> Result<()> {
        self.text_memory.add(4 * bytes.len())
    }

    fn declared_size(&self, stream: &CosDictionary) -> Result<Option<u64>> {
        let params = self.document.direct(&stream.key("Params"))?;
        let size = params.as_dictionary().map(|params| params.key("Size"));
        let size = self.document.direct(&size.unwrap_or_default())?;
        Ok(match size.value() {
            CosValue::Integer(size) => u64::try_from(*size).ok(),
            _ => None,
        })
    }
}
