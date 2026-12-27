// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/font/cmap/PDCMap.java, CMapFactory.java,
// CMapFile.java

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::sync::Arc;

use vera_font::cmap::{CMap, predefined_cmap};
use vera_font::program::CidMapping;
use vera_font::tables::character_collections;
use vera_parser::cos::{CosKey, CosObject, CosType, FilterFlags};
use vera_parser::limits::{Budget, Memory};
use vera_parser::source::ByteSource;
use vera_parser::{Error, Result};

use super::FontCaches;
use crate::PdfSpecification;

/// A parsed CMap. Two of them with the same ID are the same object in Java.
#[derive(Debug, Clone)]
pub struct SharedCMap {
    id: u64,
    data: Arc<CMapData>,
}

#[derive(Debug)]
enum CMapData {
    Predefined(&'static CMap),
    Embedded(Box<CMap>),
}

impl SharedCMap {
    pub(super) fn id(&self) -> u64 {
        self.id
    }

    pub(super) fn cid_mapping(&self) -> Arc<dyn CidMapping> {
        self.data.clone()
    }
}

impl Deref for SharedCMap {
    type Target = CMap;

    fn deref(&self) -> &CMap {
        self.data.cmap()
    }
}

impl CMapData {
    fn cmap(&self) -> &CMap {
        match self {
            CMapData::Predefined(cmap) => cmap,
            CMapData::Embedded(cmap) => cmap,
        }
    }
}

impl CidMapping for CMapData {
    fn to_cid(&self, code: i32) -> i32 {
        self.cmap().to_cid(code)
    }

    fn contains_code(&self, code: i32) -> bool {
        self.cmap().contains_code(code)
    }
}

/// Estimated bytes of a CMap without entries.
const CMAP_BYTES: usize = 1000;

/// `StaticResources.cMapCache`
#[derive(Debug, Default)]
pub(super) struct CMapCache {
    last_id: u64,
    predefined: HashMap<String, SharedCMap>,
    embedded: HashMap<CosKey, EmbeddedCMap>,
}

#[derive(Debug, Clone)]
struct EmbeddedCMap {
    cmap: SharedCMap,
    /// The entries of `UseCMap` have been added.
    is_complete: bool,
}

impl CMapCache {
    fn shared(&mut self, data: CMapData) -> SharedCMap {
        self.last_id += 1;
        SharedCMap {
            id: self.last_id,
            data: Arc::new(data),
        }
    }

    fn predefined(&mut self, name: &str) -> Option<SharedCMap> {
        if let Some(cmap) = self.predefined.get(name) {
            return Some(cmap.clone());
        }
        let cmap = self.shared(CMapData::Predefined(predefined_cmap(name)?));
        // the cache is not asked for an empty name
        if !name.is_empty() {
            self.predefined.insert(name.to_owned(), cmap.clone());
        }
        Some(cmap)
    }

    fn embedded(
        &mut self,
        key: CosKey,
        stream: &CosObject,
        memory: &Memory,
    ) -> Result<EmbeddedCMap> {
        if let Some(cmap) = self.embedded.get(&key) {
            return Ok(cmap.clone());
        }
        let cmap = match parse(stream, memory.budget()) {
            Err(error) if error.is_io() => CMap::default(),
            result => result?,
        };
        memory.add(CMAP_BYTES + cmap.memory_bytes())?;
        let cmap = EmbeddedCMap {
            cmap: self.shared(CMapData::Embedded(Box::new(cmap))),
            is_complete: false,
        };
        self.embedded.insert(key, cmap.clone());
        Ok(cmap)
    }

    /// `CMap.useCMap`: every user of the CMap sees the new entries.
    fn complete(
        &mut self,
        key: CosKey,
        used: Option<&CMap>,
        memory: &Memory,
    ) -> Result<SharedCMap> {
        let entry = self
            .embedded
            .get_mut(&key)
            .ok_or_else(|| Error::runtime("CMap is not parsed"))?;
        if let Some(used) = used {
            let mut cmap = CMap::clone(&entry.cmap);
            memory.add(cmap.memory_bytes() + used.memory_bytes())?;
            cmap.use_cmap(used);
            entry.cmap.data = Arc::new(CMapData::Embedded(Box::new(cmap)));
        }
        entry.is_complete = true;
        Ok(entry.cmap.clone())
    }
}

fn parse(stream: &CosObject, budget: &Arc<Budget>) -> Result<CMap> {
    let mut data = stream
        .data(FilterFlags::Decode)?
        .ok_or_else(|| Error::runtime("CMap is not a stream"))?;
    CMap::parse(ByteSource::from_stream(&mut *data, budget)?)
}

fn stream_key(stream: &CosObject) -> Result<CosKey> {
    stream
        .object_key()
        .ok_or_else(|| Error::runtime("CMap stream without object key"))
}

/// `CIDSystemInfo` of a CMap or a CIDFont.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CidSystemInfo {
    pub registry: Option<String>,
    pub ordering: Option<String>,
    pub supplement: Option<i64>,
}

impl CidSystemInfo {
    pub(super) fn new(object: &CosObject) -> Self {
        CidSystemInfo {
            registry: object.string_key("Registry"),
            ordering: object.string_key("Ordering"),
            supplement: object.integer_key("Supplement"),
        }
    }

    fn predefined(cmap_name: &str, specification: PdfSpecification) -> Self {
        let index = match specification {
            PdfSpecification::PdfReference1_4 => 0,
            PdfSpecification::Iso32000_1_7 => 1,
            PdfSpecification::Iso32000_2_0 => 2,
        };
        let info = character_collections(cmap_name).and_then(|collections| collections[index]);
        info.map_or_else(Self::default, |info| CidSystemInfo {
            registry: Some(info.registry.to_owned()),
            ordering: Some(info.ordering.to_owned()),
            supplement: Some(info.supplement.into()),
        })
    }
}

/// `PDCMap`: the name of a predefined CMap or an embedded one.
#[derive(Debug)]
pub struct PdCMap {
    object: CosObject,
    file: OnceCell<Option<SharedCMap>>,
}

impl PdCMap {
    pub fn new(object: CosObject) -> Self {
        PdCMap {
            object,
            file: OnceCell::new(),
        }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// `None` if `CMapName` of an embedded CMap is neither a name nor a string.
    pub fn name(&self) -> Option<String> {
        match self.object.cos_type() {
            CosType::Name => self.object.string(),
            CosType::Stream => match self.object.key("CMapName") {
                Some(name) if !name.is_empty() => name.string(),
                _ => Some(String::new()),
            },
            _ => Some(String::new()),
        }
    }

    /// `isIdentity()`, false without a name.
    pub fn is_identity(&self) -> bool {
        self.name()
            .is_some_and(|name| name.starts_with("Identity-"))
    }

    pub fn is_embedded(&self) -> bool {
        self.object.cos_type() == CosType::Stream
    }

    pub fn embedded_file(&self) -> Option<CMapFile> {
        self.is_embedded()
            .then(|| CMapFile::new(self.object.direct_base()))
    }

    /// `getUseCMap()`
    pub fn used_cmap(&self) -> Option<PdCMap> {
        let used = self.object.key("UseCMap")?;
        (!used.is_empty()).then(|| PdCMap::new(used))
    }

    /// `getCMapFile()`: `None` for an unknown name and for an object that is
    /// neither a name nor a stream.
    pub fn file(&self, caches: &mut FontCaches) -> Result<Option<SharedCMap>> {
        self.load(caches, &mut HashSet::new())
    }

    fn load(
        &self,
        caches: &mut FontCaches,
        users: &mut HashSet<CosKey>,
    ) -> Result<Option<SharedCMap>> {
        if let Some(file) = self.file.get() {
            return Ok(file.clone());
        }
        let file = match self.object.cos_type() {
            CosType::Stream => Some(self.load_embedded(caches, users)?),
            CosType::Name => self.name().and_then(|name| caches.cmaps.predefined(&name)),
            _ => None,
        };
        Ok(self.file.get_or_init(|| file).clone())
    }

    fn load_embedded(
        &self,
        caches: &mut FontCaches,
        users: &mut HashSet<CosKey>,
    ) -> Result<SharedCMap> {
        let stream = self.object.direct_base();
        let key = stream_key(&stream)?;
        let entry = caches.cmaps.embedded(key, &stream, &caches.memory)?;
        if entry.is_complete {
            return Ok(entry.cmap);
        }
        let used = match self.used_cmap() {
            Some(used) => {
                if !users.insert(key) {
                    return Err(Error::runtime("Loop inside CMap"));
                }
                if users.len() > caches.memory.budget().limits().max_depth {
                    return Err(Error::Limit("nesting of CMaps"));
                }
                used.load(caches, users)?
            }
            None => None,
        };
        caches.cmaps.complete(key, used.as_deref(), &caches.memory)
    }

    /// Asks the used CMaps as well: their `bfrange` entries are not copied.
    pub fn to_unicode(&self, code: i32, caches: &mut FontCaches) -> Result<Option<String>> {
        let Some(file) = self.file(caches)? else {
            return Ok(None);
        };
        if let Some(text) = file.to_unicode(code) {
            return Ok(Some(text));
        }
        match self.used_cmap() {
            Some(used) => used.to_unicode(code, caches),
            None => Ok(None),
        }
    }

    /// `getCIDSystemInfo()`: `None` if an embedded CMap has none.
    pub fn cid_system_info(&self, caches: &FontCaches) -> Result<Option<CidSystemInfo>> {
        if let Some(name) = self.object.name() {
            let info = CidSystemInfo::predefined(&name.value(), caches.specification);
            return Ok(Some(info));
        }
        let info = self
            .object
            .key("CIDSystemInfo")
            .ok_or_else(|| Error::runtime("Encoding of a Type 0 font is not a CMap"))?;
        let info = match info.cos_type() {
            CosType::Array => info.at(0).unwrap_or_default(),
            _ => info,
        };
        Ok((info.cos_type() == CosType::Dictionary).then(|| CidSystemInfo::new(&info)))
    }
}

/// `CMapFile`: does not add the entries of `UseCMap` itself, but sees them
/// after a [`PdCMap`] has done so.
#[derive(Debug)]
pub struct CMapFile {
    stream: CosObject,
}

impl CMapFile {
    fn new(stream: CosObject) -> Self {
        CMapFile { stream }
    }

    /// `WMode` of the stream dictionary.
    pub fn dictionary_w_mode(&self) -> i32 {
        self.stream.integer_key("WMode").unwrap_or_default() as i32
    }

    pub fn w_mode(&self, caches: &mut FontCaches) -> Result<i32> {
        Ok(self.cmap(caches)?.w_mode())
    }

    pub fn max_cid(&self, caches: &mut FontCaches) -> Result<i32> {
        Ok(self.cmap(caches)?.max_cid())
    }

    fn cmap(&self, caches: &mut FontCaches) -> Result<SharedCMap> {
        let key = stream_key(&self.stream)?;
        Ok(caches
            .cmaps
            .embedded(key, &self.stream, &caches.memory)?
            .cmap)
    }
}
