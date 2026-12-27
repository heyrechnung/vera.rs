// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: PSParser.java, COSParser.java

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use vera_parser::cos::{CosString, Name};
use vera_parser::filter::BufferedStream;
use vera_parser::limits::{Budget, Memory};
use vera_parser::parser::{BaseParser, Keyword, TokenType};
use vera_parser::stream::ByteStream;
use vera_parser::{Error, Result};

use super::{ArrayId, PsObject};

/// Estimated bytes of an object in a vector that grows.
pub(super) const OBJECT_BYTES: usize = 64;
/// Estimated bytes of an array, a string or a name besides its content.
const HEAP_BYTES: usize = 80;

#[derive(Debug, Default)]
pub(super) struct PsArray {
    pub items: Vec<PsObject>,
    /// `ArrayList.modCount`, for changes by `put`.
    pub modifications: usize,
}

/// `PSParser`: reads PostScript objects and executes them on its operand stack
/// and user dictionary. A `PostScriptException` is an [`Error::Io`].
pub struct PsParser {
    base: BaseParser<BufferedStream>,
    objects: VecDeque<PsObject>,
    integers: VecDeque<i64>,
    /// False if the current token still has to be processed.
    flag: bool,
    depth: usize,
    pub(super) arrays: Vec<PsArray>,
    pub(super) memory: Memory,
    pub(super) stack: Vec<PsObject>,
    pub(super) user_dict: HashMap<String, PsObject>,
}

impl PsParser {
    pub fn new(stream: Box<dyn ByteStream>, budget: &Arc<Budget>) -> Result<Self> {
        let source = BufferedStream::new(stream)?;
        Ok(Self::with_base(BaseParser::new_postscript(source), budget))
    }

    /// `base` must be a tokenizer for PostScript.
    pub fn with_base(base: BaseParser<BufferedStream>, budget: &Arc<Budget>) -> Self {
        PsParser {
            base,
            objects: VecDeque::new(),
            integers: VecDeque::new(),
            flag: true,
            depth: 0,
            arrays: Vec::new(),
            memory: Memory::new(budget),
            stack: Vec::new(),
            user_dict: HashMap::new(),
        }
    }

    pub(crate) fn budget(&self) -> &Arc<Budget> {
        self.memory.budget()
    }

    pub fn base(&self) -> &BaseParser<BufferedStream> {
        &self.base
    }

    pub fn base_mut(&mut self) -> &mut BaseParser<BufferedStream> {
        &mut self.base
    }

    /// `getObjectFromUserDict`
    pub fn user_dict_entry(&self, key: &str) -> Option<&PsObject> {
        self.user_dict.get(key)
    }

    pub fn user_dict(&self) -> impl Iterator<Item = (&str, &PsObject)> {
        self.user_dict
            .iter()
            .map(|(key, value)| (key.as_str(), value))
    }

    pub fn operand_stack(&self) -> &[PsObject] {
        &self.stack
    }

    /// The items of an array or procedure.
    pub fn array_items(&self, object: &PsObject) -> Option<&[PsObject]> {
        match object {
            PsObject::Array(id) | PsObject::Procedure(id) => {
                self.arrays.get(id.0).map(|array| array.items.as_slice())
            }
            _ => None,
        }
    }

    /// `nextObject()`: empty at the end of an array or of the source, and for
    /// anything that is not an object. An integer is returned after the two
    /// tokens behind it were read, so the current token can already be the end
    /// of the source.
    pub fn next_object(&mut self) -> Result<PsObject> {
        if let Some(object) = self.objects.pop_front() {
            return Ok(object);
        }
        loop {
            if std::mem::replace(&mut self.flag, true) {
                self.base.next_token()?;
            }
            if self.base.token().token_type != TokenType::Integer {
                break;
            }
            self.integers.push_back(self.base.token().integer);
            if self.integers.len() == 3
                && let Some(value) = self.integers.pop_front()
            {
                return Ok(PsObject::Integer(value));
            }
        }
        let token = self.base.token();
        if matches!(
            token.token_type,
            TokenType::Keyword | TokenType::LitString | TokenType::HexString | TokenType::Name
        ) {
            self.memory.add(HEAP_BYTES + token.bytes().len())?;
        }
        if token.is_keyword(Keyword::R) && self.integers.len() == 2 {
            self.integers.clear();
            return Ok(PsObject::Reference);
        }
        if let Some(value) = self.integers.pop_front() {
            self.objects
                .extend(self.integers.drain(..).map(PsObject::Integer));
            self.flag = false;
            return Ok(PsObject::Integer(value));
        }
        Ok(match token.token_type {
            TokenType::Keyword => match token.keyword {
                None => PsObject::Operator(Name::new(token.bytes())),
                Some(Keyword::Null) => PsObject::Null,
                Some(Keyword::True) => PsObject::Boolean(true),
                Some(Keyword::False) => PsObject::Boolean(false),
                Some(_) => PsObject::Empty,
            },
            TokenType::Real => PsObject::Real(token.real),
            TokenType::LitString => {
                PsObject::String(Arc::new(CosString::new(token.bytes(), false)))
            }
            TokenType::HexString => PsObject::String(Arc::new(CosString::new(token.bytes(), true))),
            TokenType::Name => PsObject::Name(Name::new(token.bytes())),
            // Java returns names here, not operators, so they are never executed
            TokenType::OpenDict => PsObject::Name(Name::from("<<")),
            TokenType::CloseDict => PsObject::Name(Name::from(">>")),
            TokenType::OpenArray => PsObject::Array(self.array()?),
            TokenType::StartProc => PsObject::Procedure(self.array()?),
            TokenType::None
            | TokenType::Integer
            | TokenType::CloseArray
            | TokenType::EndProc
            | TokenType::Eof => PsObject::Empty,
        })
    }

    /// `getArray()`: an array may end like a procedure and vice versa.
    fn array(&mut self) -> Result<ArrayId> {
        if self.depth >= self.budget().limits().max_depth {
            return Err(Error::Limit("nesting depth"));
        }
        self.depth += 1;
        let mut items = Vec::new();
        loop {
            let item = self.next_object()?;
            if matches!(item, PsObject::Empty) {
                break;
            }
            self.memory.add(OBJECT_BYTES)?;
            items.push(item);
        }
        self.depth -= 1;
        match self.base.token().token_type {
            TokenType::CloseArray | TokenType::EndProc => self.add_array(items),
            _ => Err(Error::io("invalid pdf array")),
        }
    }

    pub(super) fn add_array(&mut self, items: Vec<PsObject>) -> Result<ArrayId> {
        self.memory.add(HEAP_BYTES)?;
        self.arrays.push(PsArray {
            items,
            modifications: 0,
        });
        Ok(ArrayId(self.arrays.len() - 1))
    }
}
