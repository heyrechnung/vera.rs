// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/parser/COSParser.java,
// NotSeekableCOSParser.java

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Weak};

use super::base_parser::{BaseParser, TokenSource};
use super::token::{Keyword, Token, TokenType};
use crate::cos::{
    CosArray, CosDictionary, CosKey, CosObject, CosString, CosType, Name, ObjectResolver,
};
use crate::document::DocumentInner;
use crate::filter::BufferedStream;
use crate::limits::{Budget, Memory};
use crate::source::SeekableInput;
use crate::{Error, Result};

/// How much of the nesting limit one object load inside another one uses. It
/// takes several stack frames.
pub(crate) const LOAD_DEPTH: usize = 8;

/// Objects and flags that a parser keeps between two calls of `nextObject`.
#[derive(Debug)]
pub(crate) struct ParserQueues {
    pub objects: VecDeque<CosObject>,
    pub integers: VecDeque<i64>,
    /// False if the current token still has to be processed.
    pub flag: bool,
    pub key_of_current_object: Option<CosKey>,
    /// Streams that are waiting for their `Length` to be loaded.
    pub stream_start_offsets: Vec<i64>,
}

impl Default for ParserQueues {
    fn default() -> Self {
        ParserQueues {
            objects: VecDeque::new(),
            integers: VecDeque::new(),
            flag: true,
            key_of_current_object: None,
            stream_start_offsets: Vec::new(),
        }
    }
}

/// Java parses all objects of a source with one parser. What it remembers
/// from the last object can influence how a broken object is read.
#[derive(Debug, Default)]
pub(crate) struct ParserState {
    pub token: Token,
    pub queues: ParserQueues,
    pub offset: i64,
}

/// Which of the parsers of a document is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParserId {
    File,
    /// Number of the object stream.
    ObjectStream(i64),
}

/// State of all parsers of a document, handed down while objects load each
/// other.
#[derive(Debug, Default)]
pub(crate) struct LoadContext {
    pub depth: usize,
    file: ParserState,
    object_streams: HashMap<i64, ParserState>,
    shared_names: HashSet<Name>,
}

impl LoadContext {
    pub fn state(&mut self, id: ParserId) -> &mut ParserState {
        match id {
            ParserId::File => &mut self.file,
            ParserId::ObjectStream(number) => self.object_streams.entry(number).or_default(),
        }
    }
}

/// The document a parser works for.
pub(crate) struct Host<'a> {
    pub document: &'a DocumentInner,
    pub context: &'a mut LoadContext,
    pub id: ParserId,
}

/// Adds the part of a dictionary that only a seekable parser can read.
pub trait ObjectSource: TokenSource {
    fn finish_dictionary(
        parser: &mut CosParser<'_, Self>,
        dictionary: CosDictionary,
    ) -> Result<CosObject>;

    /// `COSParser.getErrorMessage(String)`
    fn object_error_message(&self, message: &str, key: Option<CosKey>) -> String;
}

impl ObjectSource for BufferedStream {
    fn finish_dictionary(
        _: &mut CosParser<'_, Self>,
        dictionary: CosDictionary,
    ) -> Result<CosObject> {
        Ok(dictionary.into())
    }

    fn object_error_message(&self, message: &str, key: Option<CosKey>) -> String {
        match key {
            Some(key) => format!("{message}(object key = {key})"),
            None => self.error_message(message),
        }
    }
}

/// `COSParser`: reads objects. References are found by looking ahead over up
/// to two integers, which stay in a queue if they turn out to be numbers.
pub struct CosParser<'a, S> {
    pub(crate) base: BaseParser<S>,
    pub(crate) queues: ParserQueues,
    pub(super) host: Option<Host<'a>>,
    pub(super) depth: usize,
    max_depth: usize,
    /// For the objects of a parser without a document.
    memory: Option<Arc<Memory>>,
}

/// Estimated bytes of an array or dictionary without its content.
const COLLECTION_BYTES: usize = 64;
/// Estimated bytes of an object in an array. Twice as much is in use while the
/// array grows.
const ITEM_BYTES: usize = 40;
/// Estimated bytes of a dictionary entry.
const ENTRY_BYTES: usize = 72;
/// Estimated bytes of an entry behind the first ones, which has an index.
const INDEXED_ENTRY_BYTES: usize = 240;
const MAX_ENTRIES_WITHOUT_INDEX: usize = 32;
const REFERENCE_BYTES: usize = 48;
const NAME_BYTES: usize = 32;
/// Names up to this length are kept once for the whole document, as long as
/// there are not too many.
const MAX_SHARED_NAME_BYTES: usize = 32;
const MAX_SHARED_NAMES: usize = 4096;
/// Estimated bytes of a string or name besides its content.
pub(super) const STRING_BYTES: usize = 80;

impl<S: ObjectSource> CosParser<'static, S> {
    /// A parser without a document. References it reads lead nowhere.
    /// The memory for its objects is free again when the parser is dropped.
    pub fn new(source: S, budget: &Arc<Budget>) -> Self {
        Self::with_memory(source, &Arc::new(Memory::new(budget)))
    }

    pub(super) fn with_memory(source: S, memory: &Arc<Memory>) -> Self {
        CosParser {
            base: BaseParser::new(source),
            queues: ParserQueues::default(),
            host: None,
            depth: 0,
            max_depth: memory.budget().limits().max_depth,
            memory: Some(Arc::clone(memory)),
        }
    }
}

impl<'a> CosParser<'a, SeekableInput> {
    /// Continues with the state in the context. [`Self::park`] puts it back.
    pub(crate) fn for_document(source: SeekableInput, host: Host<'a>) -> Self {
        let mut base = BaseParser::new(source);
        base.set_budget(host.document.budget().clone());
        let mut parser = CosParser {
            base,
            queues: ParserQueues::default(),
            depth: host.context.depth,
            max_depth: host.document.max_depth(),
            memory: None,
            host: Some(host),
        };
        parser.unpark();
        parser
    }

    /// Hands the state over to the context, before other objects are loaded
    /// and when the parser is done.
    pub(crate) fn park(&mut self) {
        let offset = self.base.source.offset();
        if let Some(host) = &mut self.host {
            *host.context.state(host.id) = ParserState {
                token: std::mem::take(&mut self.base.token),
                queues: std::mem::take(&mut self.queues),
                offset,
            };
        }
    }

    fn unpark(&mut self) {
        if let Some(host) = &mut self.host {
            let state = std::mem::take(host.context.state(host.id));
            self.base.token = state.token;
            self.queues = state.queues;
            // the offset was valid for this source before
            let _ = self.base.source.seek(state.offset);
        }
    }

    /// Lets the document load objects, which may use this same parser.
    /// `None` without a document.
    pub(crate) fn with_document<T>(
        &mut self,
        load: impl FnOnce(&DocumentInner, &mut LoadContext) -> T,
    ) -> Option<T> {
        self.park();
        let host = self.host.as_mut()?;
        let depth = std::mem::replace(&mut host.context.depth, self.depth);
        let result = load(host.document, host.context);
        host.context.depth = depth;
        self.unpark();
        Some(result)
    }
}

impl<S: ObjectSource> CosParser<'_, S> {
    pub fn base(&self) -> &BaseParser<S> {
        &self.base
    }

    pub fn base_mut(&mut self) -> &mut BaseParser<S> {
        &mut self.base
    }

    pub fn source(&self) -> &S {
        &self.base.source
    }

    pub fn source_mut(&mut self) -> &mut S {
        &mut self.base.source
    }

    pub(super) fn error(&self, message: &str) -> Error {
        Error::Io(self.error_message(message))
    }

    pub(super) fn error_message(&self, message: &str) -> String {
        self.base
            .source
            .object_error_message(message, self.queues.key_of_current_object)
    }

    pub(super) fn token_type(&self) -> TokenType {
        self.base.token.token_type
    }

    /// `clear()` of `PDFParser`
    pub(crate) fn clear(&mut self) {
        self.queues.objects.clear();
        self.queues.integers.clear();
        self.queues.flag = true;
    }

    fn next_token_if_needed(&mut self) -> Result<()> {
        if std::mem::replace(&mut self.queues.flag, true) {
            self.base.next_token()?;
        }
        Ok(())
    }

    fn memory(&self) -> Option<&Memory> {
        match &self.host {
            Some(host) => Some(host.document.object_memory()),
            None => self.memory.as_deref(),
        }
    }

    pub(super) fn count_memory(&self, bytes: usize) -> Result<()> {
        self.memory().map_or(Ok(()), |memory| memory.add(bytes))
    }

    pub(super) fn count_steps(&self, count: u64) -> Result<()> {
        self.memory()
            .map_or(Ok(()), |memory| memory.budget().steps(count))
    }

    pub(super) fn enter(&mut self) -> Result<()> {
        if self.depth >= self.max_depth {
            return Err(Error::Limit("nesting depth"));
        }
        self.depth += 1;
        Ok(())
    }

    pub(super) fn leave(&mut self) {
        self.depth -= 1;
    }

    fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.enter()?;
        let result = read(self);
        self.leave();
        result
    }

    fn reference(&self, key: CosKey) -> Result<CosObject> {
        self.count_memory(REFERENCE_BYTES)?;
        let resolver: Weak<dyn ObjectResolver> = match &self.host {
            Some(host) => host.document.resolver(),
            None => Weak::<DocumentInner>::new(),
        };
        Ok(CosObject::reference(key, resolver))
    }

    /// `nextObject()`: empty at the end of an array, a dictionary or the
    /// source, and for anything that is not an object.
    pub fn next_object(&mut self) -> Result<CosObject> {
        if let Some(object) = self.queues.objects.pop_front() {
            return Ok(object);
        }
        loop {
            self.next_token_if_needed()?;
            if self.token_type() != TokenType::Integer {
                break;
            }
            self.queues.integers.push_back(self.base.token.integer);
            if self.queues.integers.len() == 3
                && let Some(value) = self.queues.integers.pop_front()
            {
                return Ok(value.into());
            }
        }
        if self.base.token.is_keyword(Keyword::R) && self.queues.integers.len() == 2 {
            let generation = self.queues.integers.pop_back().unwrap_or_default();
            let number = self.queues.integers.pop_back().unwrap_or_default();
            return self.reference(CosKey::new(number as i32, generation as i32));
        }
        if let Some(value) = self.queues.integers.pop_front() {
            while let Some(next) = self.queues.integers.pop_front() {
                self.queues.objects.push_back(next.into());
            }
            self.queues.flag = false;
            return Ok(value.into());
        }
        if matches!(
            self.token_type(),
            TokenType::LitString | TokenType::HexString
        ) {
            self.count_memory(STRING_BYTES + self.base.token.value.len())?;
        }
        let token = &mut self.base.token;
        Ok(match token.token_type {
            TokenType::Keyword => match token.keyword {
                Some(Keyword::Null) => CosObject::null(),
                Some(Keyword::True) => true.into(),
                Some(Keyword::False) => false.into(),
                _ => CosObject::empty(),
            },
            TokenType::Real => token.real.into(),
            TokenType::LitString => {
                let string = CosString::new(token.value.as_slice(), false);
                self.decrypted(string)?
            }
            TokenType::HexString => {
                let string = self.hex_string();
                self.decrypted(string)?
            }
            TokenType::Name => self.token_name()?.into(),
            TokenType::OpenArray => {
                self.queues.flag = false;
                self.nested(Self::array)?
            }
            TokenType::OpenDict => {
                self.queues.flag = false;
                self.nested(Self::dictionary)?
            }
            _ => CosObject::empty(),
        })
    }

    /// The current token as a string.
    pub(super) fn hex_string(&self) -> CosString {
        let token = &self.base.token;
        let mut string = CosString::new(token.value.as_slice(), true);
        string.hex_count = token.hex_count;
        string.contains_only_hex = token.contains_only_hex;
        string
    }

    /// `decryptCOSString`: strings in object streams are not encrypted
    /// themselves.
    fn decrypted(&self, mut string: CosString) -> Result<CosObject> {
        if let (
            Some(Host {
                document,
                id: ParserId::File,
                ..
            }),
            Some(key),
        ) = (&self.host, self.queues.key_of_current_object)
        {
            document.decrypt_string(key, &mut string)?;
        }
        Ok(string.into())
    }

    /// `getArray()`
    pub(super) fn array(&mut self) -> Result<CosObject> {
        self.next_token_if_needed()?;
        if self.token_type() != TokenType::OpenArray {
            return Ok(CosObject::empty());
        }
        let mut items = Vec::new();
        loop {
            let item = self.next_object()?;
            if item.is_empty() {
                break;
            }
            self.count_memory(2 * ITEM_BYTES)?;
            items.push(item);
        }
        if self.host.is_some() {
            items.shrink_to_fit();
        }
        if let Some(memory) = self.memory() {
            memory.reduce(items.len() * ITEM_BYTES);
            memory.add(COLLECTION_BYTES)?;
        }
        if self.token_type() != TokenType::CloseArray {
            return Err(self.error("invalid pdf array"));
        }
        Ok(CosArray::new(items).into())
    }

    /// `getName()`: empty if the next token is not a name.
    pub(super) fn name(&mut self) -> Result<Option<Name>> {
        self.next_token_if_needed()?;
        match self.token_type() {
            TokenType::Name => self.token_name().map(Some),
            _ => Ok(None),
        }
    }

    /// The current token as a name.
    fn token_name(&mut self) -> Result<Name> {
        let bytes = self.base.token.value.as_slice();
        let shared_names = self
            .host
            .as_mut()
            .map(|host| &mut host.context.shared_names);
        let shared_names = shared_names.filter(|_| bytes.len() <= MAX_SHARED_NAME_BYTES);
        if let Some(name) = shared_names.as_ref().and_then(|names| names.get(bytes)) {
            return Ok(name.clone());
        }
        let name = Name::new(bytes);
        if let Some(names) = shared_names.filter(|names| names.len() < MAX_SHARED_NAMES) {
            names.insert(name.clone());
        }
        self.count_memory(NAME_BYTES + name.as_bytes().len())?;
        Ok(name)
    }

    /// `getDictionary()`
    pub(crate) fn dictionary(&mut self) -> Result<CosObject> {
        self.next_token_if_needed()?;
        if self.token_type() != TokenType::OpenDict {
            return Ok(CosObject::empty());
        }
        let mut dictionary = CosDictionary::new();
        while let Some(key) = self.name()? {
            let value = self.next_object()?;
            self.count_memory(if dictionary.len() < MAX_ENTRIES_WITHOUT_INDEX {
                ENTRY_BYTES
            } else {
                INDEXED_ENTRY_BYTES
            })?;
            dictionary.set_key(key, value);
        }
        self.count_memory(COLLECTION_BYTES)?;
        if self.host.is_some() {
            dictionary.entries.shrink_to_fit();
        }
        if self.token_type() != TokenType::CloseDict {
            return Err(self.error("invalid pdf dictionary"));
        }
        S::finish_dictionary(self, dictionary)
    }
}

/// True if `getType()` is `COS_DICT` for an object that is not a reference.
pub(super) fn is_plain_dictionary(object: &CosObject) -> bool {
    !object.is_indirect() && object.cos_type() == CosType::Dictionary
}
