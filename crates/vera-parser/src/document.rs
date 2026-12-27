// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/COSDocument.java,
// cos/COSBody.java, io/Reader.java, io/COSXRefTableReader.java,
// parser/XRefReader.java

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock, Weak};

use crate::cos::{
    CosKey, CosObject, CosString, CosTrailer, CosValue, FilterFlags, ObjectResolver,
    StreamDecryptor,
};
use crate::encryption::SecurityHandler;
use crate::java::JavaHashMap;
use crate::limits::{Budget, Memory};
use crate::parser::{
    CosHeader, CosParser, Host, LOAD_DEPTH, LoadContext, ObjectStream, ParserId, XrefScan,
};
use crate::source::{ByteSource, SeekableInput, SourceKind};
use crate::stream::ByteStream;
use crate::{Error, Limits, Result};

/// Estimated bytes of an xref entry, its object without content and the places
/// of the object in lists of all objects.
const XREF_ENTRY_BYTES: usize = 500;

/// Finding an object takes about as long as three operators of a page.
const REFERENCE_STEPS: u64 = 3;

const ENCRYPTED_PDF: &str = "encrypted PDF with unknown or wrong password";

#[derive(Debug, Clone, Default)]
pub struct OpenOptions {
    /// Without a password the empty one is tried.
    pub password: Option<Vec<u8>>,
    /// `None` stands for [`Limits::for_file_size`].
    pub limits: Option<Limits>,
}

/// Where the xref places an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectLocation {
    /// Offset in the file, counted from the header.
    Offset(i64),
    /// Number of the object stream that contains the object.
    ObjectStream(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XrefKind {
    Table,
    Stream,
}

/// `COSDocument`: an opened PDF file. Objects are parsed when they are asked
/// for and then kept. Cloning is cheap, the copies share everything.
///
/// References hold the document weakly. They lead nowhere once the last copy
/// is dropped.
#[derive(Clone)]
pub struct Document {
    inner: Arc<DocumentInner>,
    is_linearized: bool,
}

impl Document {
    /// Opens a file the way veraPDF opens a path.
    pub fn open(bytes: impl Into<Arc<[u8]>>) -> Result<Self> {
        let source = ByteSource::new(bytes.into(), SourceKind::File);
        Self::open_source(source, &OpenOptions::default())
    }

    /// For embedded files create the source with [`ByteSource::from_stream`],
    /// it chooses the [`SourceKind`] by size like Java.
    pub fn open_source(source: ByteSource, options: &OpenOptions) -> Result<Self> {
        let limits = options.limits.clone();
        let limits = limits.unwrap_or_else(|| Limits::for_file_size(source.len()));
        let source = source.charged_to(&Budget::new(limits));
        Self::load(source, options.password.as_deref())
    }

    /// Opens a PDF file read from a stream of another one. Both use up the same
    /// budget.
    pub fn open_embedded(source: ByteSource) -> Result<Self> {
        Self::load(source, None)
    }

    fn load(source: ByteSource, password: Option<&[u8]>) -> Result<Self> {
        let inner = Arc::new_cyclic(|this| DocumentInner::new(this.clone(), source));
        inner.load_xref()?;
        inner.check_can_be_decrypted(password)?;
        let is_linearized =
            inner.with_context(|context| inner.parse(context, |parser| parser.is_linearized()))?;
        inner.recorded_error()?;
        Ok(Document {
            inner,
            is_linearized,
        })
    }

    pub fn source(&self) -> &ByteSource {
        &self.inner.source
    }

    pub fn limits(&self) -> &Limits {
        self.budget().limits()
    }

    pub fn budget(&self) -> &Arc<Budget> {
        self.inner.budget()
    }

    /// `getObject(COSKey)`: empty if the document has no such object.
    pub fn object(&self, key: CosKey) -> Result<CosObject> {
        self.inner
            .with_context(|context| self.inner.object(key, context))
    }

    /// `setObject(COSKey, COSObject)`: every reference to `key` leads to
    /// `object` from now on. Copies that were handed out before stay as they
    /// are. Ignored if the xref does not list the key.
    pub fn replace_object(&self, key: CosKey, object: CosObject) {
        if let Some(entry) = self.inner.xref().objects.get(&key) {
            *entry.object.write().unwrap_or_else(PoisonError::into_inner) = Some(object);
        }
    }

    /// Follows references like `getDirect()`, but reports a failure instead of
    /// recording it.
    pub fn direct(&self, object: &CosObject) -> Result<CosObject> {
        self.inner
            .with_context(|context| self.inner.direct(object, context))
    }

    /// Keys of all objects in the order of the original.
    pub fn keys(&self) -> impl Iterator<Item = CosKey> {
        self.inner.xref().objects.keys().copied()
    }

    /// `getObjects()`: objects with I/O errors are left out.
    pub fn objects(&self) -> Result<Vec<CosObject>> {
        self.keys()
            .filter_map(|key| self.readable_object(key).transpose())
            .collect()
    }

    /// `getObjectsMap()`: objects with I/O errors are left out.
    pub fn objects_map(&self) -> Result<JavaHashMap<CosKey, CosObject>> {
        let mut objects = JavaHashMap::new();
        for key in self.keys() {
            if let Some(object) = self.readable_object(key)? {
                objects.insert(key, object);
            }
        }
        Ok(objects)
    }

    fn readable_object(&self, key: CosKey) -> Result<Option<CosObject>> {
        match self
            .inner
            .with_context(|context| self.inner.cached_object(key, context))
        {
            Ok(object) => Ok(Some(object)),
            Err(error) if error.is_io() => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// The first runtime error since the last [`Self::take_error`], or a
    /// limit that was reached. veraPDF ends without a result there.
    pub fn error(&self) -> Option<Error> {
        lock(&self.inner.error)
            .clone()
            .or_else(|| self.budget().exceeded())
    }

    pub fn take_error(&self) -> Option<Error> {
        lock(&self.inner.error).take()
    }

    pub fn header(&self) -> &CosHeader {
        &self.inner.xref().header
    }

    /// `getTrailer()`: of the newest section.
    pub fn trailer(&self) -> &CosTrailer {
        &self.inner.xref().trailer
    }

    /// `getFirstTrailer()`: of the section with the lowest offset.
    pub fn first_trailer(&self) -> &CosTrailer {
        &self.inner.xref().first_trailer
    }

    /// `getLastTrailer()`: of the section with the highest offset.
    pub fn last_trailer(&self) -> &CosTrailer {
        &self.inner.xref().last_trailer
    }

    pub fn is_linearized(&self) -> bool {
        self.is_linearized
    }

    pub fn is_encrypted(&self) -> bool {
        self.inner.security.get().is_some()
    }

    pub fn is_contains_xref_stream(&self) -> bool {
        self.inner.xref().contains_xref_stream
    }

    /// `getLastTrailerOffset()`: offset of the newest section in the file.
    pub fn last_trailer_offset(&self) -> i64 {
        self.inner.xref().last_trailer_offset
    }

    /// `getLastXRefStream()`: the newest section, if it is a stream.
    pub fn last_xref_stream(&self) -> Option<&CosObject> {
        self.inner.xref().last_xref_stream.as_ref()
    }

    /// Kind of the newest section.
    pub fn last_xref_kind(&self) -> XrefKind {
        match self.last_xref_stream() {
            Some(_) => XrefKind::Stream,
            None => XrefKind::Table,
        }
    }

    /// `getPostEOFDataSize()`
    pub fn post_eof_data_size(&self) -> i8 {
        self.inner.xref().post_eof_data_size
    }

    pub fn is_xref_eol_markers_comply_pdfa(&self) -> bool {
        self.inner.xref().xref_eol_markers_comply_pdfa
    }

    pub fn is_subsection_header_space_separated(&self) -> bool {
        self.inner.xref().subsection_header_space_separated
    }

    /// `getStartXRefs()`: offsets of all sections, ascending.
    pub fn start_xrefs(&self) -> impl Iterator<Item = i64> {
        self.inner.xref().start_xrefs.iter().copied()
    }

    /// `getOffset(COSKey)`: 0 for an unknown key, the negative number of the
    /// object stream for an object in one.
    pub fn offset(&self, key: CosKey) -> i64 {
        self.inner.offset(key)
    }

    /// `None` if the xref does not list the object.
    pub fn location(&self, key: CosKey) -> Option<ObjectLocation> {
        self.inner
            .xref()
            .objects
            .get(&key)
            .map(XrefObject::location)
    }

    /// All entries of the merged xref in the order of [`Self::keys`].
    pub fn xref_entries(&self) -> impl Iterator<Item = (CosKey, ObjectLocation)> {
        self.inner
            .xref()
            .objects
            .iter()
            .map(|(key, object)| (*key, object.location()))
    }

    /// `getLastKeyNumber()`: at least 1.
    pub fn last_key_number(&self) -> i32 {
        self.keys().map(|key| key.number).fold(1, i32::max)
    }

    /// `COSDocument.getID()`
    pub fn id(&self) -> Option<CosObject> {
        self.trailer()
            .id()
            .map(|id| id.direct_base())
            .filter(|id| id.as_array().is_some())
    }
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Document")
            .field("header", self.header())
            .field("objects", &self.inner.xref().objects.len())
            .finish_non_exhaustive()
    }
}

/// The merged xref and what was found out while it was read.
#[derive(Default)]
struct Xref {
    header: CosHeader,
    objects: JavaHashMap<CosKey, XrefObject>,
    trailer: CosTrailer,
    first_trailer: CosTrailer,
    last_trailer: CosTrailer,
    start_xrefs: Vec<i64>,
    last_trailer_offset: i64,
    last_xref_stream: Option<CosObject>,
    contains_xref_stream: bool,
    post_eof_data_size: i8,
    xref_eol_markers_comply_pdfa: bool,
    subsection_header_space_separated: bool,
}

struct XrefObject {
    offset: i64,
    /// Set once the object was parsed and is not empty.
    object: RwLock<Option<CosObject>>,
}

impl XrefObject {
    fn new(offset: i64) -> Self {
        XrefObject {
            offset,
            object: RwLock::default(),
        }
    }

    fn cached(&self) -> Option<CosObject> {
        let object = self.object.read().unwrap_or_else(PoisonError::into_inner);
        object.clone().filter(|object| !object.is_empty())
    }

    /// The object that counts: the first one if two threads parsed it.
    fn cache(&self, object: CosObject) -> CosObject {
        let mut cached = self.object.write().unwrap_or_else(PoisonError::into_inner);
        match &*cached {
            Some(first) if !first.is_empty() => first.clone(),
            _ => cached.insert(object).clone(),
        }
    }

    fn location(&self) -> ObjectLocation {
        if self.offset < 0 {
            ObjectLocation::ObjectStream(self.offset.wrapping_neg())
        } else {
            ObjectLocation::Offset(self.offset)
        }
    }
}

/// The part of a document that references point to. No lock is held while
/// something is parsed, so objects may load each other.
pub(crate) struct DocumentInner {
    this: Weak<DocumentInner>,
    source: ByteSource,
    /// Taken by the objects, which stay in memory with the document.
    object_memory: Memory,
    /// Not set while the document is opened.
    xref: OnceLock<Xref>,
    encryption: OnceLock<CosObject>,
    security: OnceLock<Arc<SecurityHandler>>,
    /// By number. An error is the I/O error that opening the stream gave.
    object_streams: Mutex<HashMap<i64, Result<Arc<ObjectStream>>>>,
    /// Parser state between two loads. A second thread starts with a new one.
    idle_context: Mutex<Option<LoadContext>>,
    error: Mutex<Option<Error>>,
}

/// A poisoned lock is fine: the values are replaced as a whole.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl DocumentInner {
    fn new(this: Weak<Self>, source: ByteSource) -> Self {
        let object_memory = Memory::new(source.budget());
        DocumentInner {
            this,
            source,
            object_memory,
            xref: OnceLock::new(),
            encryption: OnceLock::new(),
            security: OnceLock::new(),
            object_streams: Mutex::default(),
            idle_context: Mutex::default(),
            error: Mutex::default(),
        }
    }

    pub fn resolver(&self) -> Weak<dyn ObjectResolver> {
        self.this.clone()
    }

    pub fn object_memory(&self) -> &Memory {
        &self.object_memory
    }

    /// Room for one load that is not nested, besides the arrays and
    /// dictionaries in it.
    pub fn max_depth(&self) -> usize {
        self.budget().limits().max_depth + LOAD_DEPTH
    }

    fn xref(&self) -> &Xref {
        // `Document` is only handed out after `load_xref`
        self.xref.get_or_init(Xref::default)
    }

    fn offset(&self, key: CosKey) -> i64 {
        self.xref()
            .objects
            .get(&key)
            .map_or(0, |object| object.offset)
    }

    /// True for a key without an offset, once the xref is complete.
    pub fn is_unknown(&self, key: CosKey) -> bool {
        self.xref.get().is_some() && self.offset(key) == 0
    }

    fn recorded_error(&self) -> Result<()> {
        lock(&self.error).take().map_or(Ok(()), Err)
    }

    fn with_context<T>(&self, load: impl FnOnce(&mut LoadContext) -> T) -> T {
        let mut context = lock(&self.idle_context).take().unwrap_or_default();
        context.depth = 0;
        let result = load(&mut context);
        *lock(&self.idle_context) = Some(context);
        result
    }

    /// Runs the parser of the file.
    fn parse<T>(
        &self,
        context: &mut LoadContext,
        read: impl FnOnce(&mut CosParser<'_, SeekableInput>) -> Result<T>,
    ) -> Result<T> {
        let host = Host {
            document: self,
            context,
            id: ParserId::File,
        };
        let mut parser = CosParser::for_document(SeekableInput::new(self.source.clone()), host);
        let result = read(&mut parser);
        parser.park();
        result
    }

    /// `Reader.init()`
    fn load_xref(&self) -> Result<()> {
        let max_entries = self.budget().limits().max_xref_entries;
        let (header, post_eof_data_size, scan) = self.with_context(|context| {
            self.parse(context, |parser| {
                let header = parser.header()?;
                let post_eof_data_size = parser.post_eof_data_size()?;
                let scan = parser.xref_infos(header.header_offset(), max_entries)?;
                Ok((header, post_eof_data_size, scan))
            })
        })?;
        self.recorded_error()?;
        let entries: usize = scan.infos.iter().map(|info| info.section.len()).sum();
        self.object_memory.add(entries * XREF_ENTRY_BYTES)?;
        if let Some(encryption) = &scan.encryption {
            let _ = self.encryption.set(encryption.clone());
        }
        let _ = self.xref.set(Xref::new(header, post_eof_data_size, scan));
        Ok(())
    }

    /// `checkDocCanBeDecrypted()`
    fn check_can_be_decrypted(&self, password: Option<&[u8]>) -> Result<()> {
        let Some(encryption) = self.encryption.get() else {
            return Ok(());
        };
        match self.security_handler(encryption, password) {
            Ok(security) => {
                self.recorded_error()?;
                let _ = self.security.set(Arc::new(security));
                Ok(())
            }
            Err(error) if error.is_io() => {
                self.recorded_error()?;
                Err(Error::InvalidPassword(ENCRYPTED_PDF.to_owned()))
            }
            Err(error) => Err(error),
        }
    }

    fn security_handler(
        &self,
        encryption: &CosObject,
        password: Option<&[u8]>,
    ) -> Result<SecurityHandler> {
        let id = self.xref().trailer.id();
        let (encryption, id) = self.with_context(|context| {
            let encryption = match encryption.reference_key() {
                // Java forgets the offset of the header here
                Some(key) => {
                    let offset = self.offset(key);
                    self.parse(context, |parser| parser.object_at(offset))?
                }
                None => encryption.clone(),
            };
            let id = self.direct(&id.unwrap_or_default(), context)?;
            let id = self.direct(&id.at(0).unwrap_or_default(), context)?;
            Ok::<_, Error>((encryption, id))
        })?;
        SecurityHandler::new(
            &encryption,
            id.as_string().map(CosString::as_bytes),
            password,
        )
    }

    /// `COSDocument.getObject(COSKey)`
    fn object(&self, key: CosKey, context: &mut LoadContext) -> Result<CosObject> {
        self.cached_object(key, context).map_err(|error| {
            if error.is_io() {
                Error::runtime(format!(
                    "Error while parsing object : {} {}",
                    key.number, key.generation
                ))
            } else {
                error
            }
        })
    }

    /// Loads the object unless that happened before. The cache is filled after
    /// the load, which may need this same object again.
    fn cached_object(&self, key: CosKey, context: &mut LoadContext) -> Result<CosObject> {
        let Some(xref) = self.xref.get() else {
            return Err(Error::runtime("Reference followed while the xref is read"));
        };
        let Some(entry) = xref.objects.get(&key) else {
            return Ok(CosObject::empty());
        };
        if let Some(object) = entry.cached() {
            return Ok(object);
        }
        let object = self.read_object(key, context)?.unwrap_or_default();
        if object.is_empty() {
            return Ok(object);
        }
        Ok(entry.cache(object))
    }

    /// `Reader.getObject(COSKey)`: `None` if the xref does not list the key.
    fn read_object(&self, key: CosKey, context: &mut LoadContext) -> Result<Option<CosObject>> {
        let xref = self.xref();
        let Some(entry) = xref.objects.get(&key) else {
            return Ok(None);
        };
        if entry.offset == 0 {
            return Ok(Some(CosObject::empty()));
        }
        if context.depth + LOAD_DEPTH > self.max_depth() {
            return Err(Error::Limit("nesting depth"));
        }
        context.depth += LOAD_DEPTH;
        let result = if entry.offset > 0 {
            let offset = entry
                .offset
                .wrapping_add(xref.header.header_offset().max(0));
            self.parse(context, |parser| parser.object_at(offset))
                .map(|mut object| {
                    object.set_object_key(key);
                    object
                })
        } else {
            self.object_in_stream(key, entry.offset, context)
        };
        context.depth -= LOAD_DEPTH;
        result.map(Some)
    }

    fn object_in_stream(
        &self,
        key: CosKey,
        offset: i64,
        context: &mut LoadContext,
    ) -> Result<CosObject> {
        let number = offset.wrapping_neg();
        let opened = lock(&self.object_streams).get(&number).cloned();
        let stream = match opened {
            Some(stream) => stream?,
            None => {
                let stream = self.open_object_stream(key, number, context).map(Arc::new);
                if !matches!(&stream, Err(error) if !error.is_io()) {
                    lock(&self.object_streams).insert(number, stream.clone());
                }
                stream?
            }
        };
        stream.object(
            key,
            Host {
                document: self,
                context,
                id: ParserId::ObjectStream(number),
            },
        )
    }

    fn open_object_stream(
        &self,
        key: CosKey,
        number: i64,
        context: &mut LoadContext,
    ) -> Result<ObjectStream> {
        let stream_key = CosKey::new((number.wrapping_neg() as i32).wrapping_neg(), 0);
        let object = if stream_key == key {
            None
        } else {
            self.read_object(stream_key, context)?
        };
        let object = self.direct(&object.unwrap_or_default(), context)?;
        let Some(stream) = object.as_stream() else {
            return Err(Error::io(format!(
                "Object number {number} should be object stream, but in fact it is {:?}",
                object.cos_type()
            )));
        };
        let mut data = stream.data_with(FilterFlags::Decode, &mut |object| {
            self.direct(object, context)
        })?;
        let source = ByteSource::from_stream(data.as_mut(), self.budget())?;

        context
            .state(ParserId::ObjectStream(number))
            .queues
            .key_of_current_object = Some(stream_key);
        let mut entry = |name| match self.direct(&stream.dictionary().key(name), context) {
            Ok(value) => match value.value() {
                CosValue::Integer(value) => Ok(*value),
                _ => Err(Error::io("Object stream has invalid N or First entry")),
            },
            Err(error) => Err(error),
        };
        let bounds = entry("N").and_then(|count| Ok((count as i32, entry("First")?)));
        bounds
            .and_then(|(count, first)| {
                let host = Host {
                    document: self,
                    context,
                    id: ParserId::ObjectStream(number),
                };
                ObjectStream::new(source, count, first, host)
            })
            .map_err(|error| match error {
                Error::Limit(_) => error,
                _ => Error::io("Object stream has invalid N or First entry"),
            })
    }

    /// `getDirect()`: follows a chain of references. Any other object is
    /// returned as it is.
    pub fn direct(&self, object: &CosObject, context: &mut LoadContext) -> Result<CosObject> {
        let Some(first) = object.reference_key() else {
            return Ok(object.clone());
        };
        let mut visited = HashSet::new();
        let mut current = self.object(first, context)?;
        while let Some(next) = current.reference_key() {
            if visited.is_empty() {
                visited.insert(first);
            }
            if !visited.insert(next) {
                return Err(Error::runtime(format!(
                    "Loop in indirect references starting from indirect object {first}"
                )));
            }
            current = self.object(next, context)?;
        }
        Ok(current)
    }

    /// `decryptCOSString` of `PDFParser`: the string stays as it is if it
    /// cannot be decrypted.
    pub fn decrypt_string(&self, key: CosKey, string: &mut CosString) -> Result<()> {
        let Some(security) = self.security.get() else {
            return Ok(());
        };
        if self.encryption.get().and_then(CosObject::object_key) == Some(key) {
            return Ok(());
        }
        match security.decrypt_string(key, string.as_bytes()) {
            Ok(value) => string.value = value,
            Err(error) if error.is_io() => {}
            Err(error) => return Err(error),
        }
        Ok(())
    }

    pub fn decrypt_stream(
        &self,
        key: CosKey,
        mut object: CosObject,
        context: &mut LoadContext,
    ) -> Result<CosObject> {
        let (Some(security), Some(stream)) = (self.security.get(), object.as_stream()) else {
            return Ok(object);
        };
        let filters = stream.direct_filters(&mut |object| self.direct(object, context))?;
        if security.decrypt_required(&filters) {
            let mut stream = stream.clone();
            let decryptor = ObjectDecryptor {
                security: security.clone(),
                key,
            };
            decryptor.decrypt(Box::new(SeekableInput::new(stream.source.clone())))?;
            stream.decryptor = Some(Arc::new(decryptor));
            object.value = stream.into();
        }
        Ok(object)
    }
}

impl ObjectResolver for DocumentInner {
    fn object(&self, key: CosKey) -> CosObject {
        self.budget()
            .steps(REFERENCE_STEPS)
            .and_then(|()| self.with_context(|context| self.object(key, context)))
            .unwrap_or_else(|error| {
                self.fail(error);
                CosObject::empty()
            })
    }

    fn fail(&self, error: Error) {
        lock(&self.error).get_or_insert(error);
    }

    fn budget(&self) -> &Arc<Budget> {
        self.source.budget()
    }
}

struct ObjectDecryptor {
    security: Arc<SecurityHandler>,
    key: CosKey,
}

impl StreamDecryptor for ObjectDecryptor {
    fn decrypt(&self, input: Box<dyn ByteStream>) -> Result<Box<dyn ByteStream>> {
        self.security.decrypt_filter(self.key, input)
    }
}

impl Xref {
    /// `COSXRefTableReader.set`
    fn new(header: CosHeader, post_eof_data_size: i8, scan: XrefScan) -> Self {
        let mut objects = JavaHashMap::new();
        let mut trailers = BTreeMap::new();
        let mut trailer = CosTrailer::default();
        for info in scan.infos {
            info.section.add_to(&mut objects, XrefObject::new);
            trailers.insert(info.start_xref, info.trailer.clone());
            trailer = info.trailer;
        }
        Xref {
            header,
            objects,
            first_trailer: trailers.values().next().cloned().unwrap_or_default(),
            last_trailer: trailers.values().next_back().cloned().unwrap_or_default(),
            start_xrefs: trailers.into_keys().collect(),
            trailer,
            last_trailer_offset: scan.last_trailer_offset,
            last_xref_stream: scan.last_xref_stream,
            contains_xref_stream: scan.contains_xref_stream,
            post_eof_data_size,
            xref_eol_markers_comply_pdfa: scan.xref_eol_markers_comply_pdfa,
            subsection_header_space_separated: scan.subsection_header_space_separated,
        }
    }
}
