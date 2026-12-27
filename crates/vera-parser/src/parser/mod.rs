// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/parser
//! Tokenizer and parsers for files, object streams, content streams, functions
//! and signatures.

mod base_parser;
mod content_stream;
mod content_tokens;
mod cos_parser;
mod function;
mod object_stream;
mod operators;
mod pdf_parser;
mod seekable_parser;
mod signature;
mod token;
mod xref;

pub use base_parser::{BaseParser, TokenSource, is_digit, is_eol};
pub use content_stream::{ContentToken, InlineImage, Operator, PdfStreamParser};
pub use content_tokens::{ContentTokens, Instruction, TokenPosition};
pub use cos_parser::{CosParser, ObjectSource};
pub use function::{FunctionToken, parse_function};
pub use operators::is_known_operator;
pub use pdf_parser::CosHeader;
pub use signature::{SignatureByteRange, signature_byte_range};
pub use token::{Keyword, Token, TokenType};

pub(crate) use cos_parser::{Host, LOAD_DEPTH, LoadContext, ParserId};
pub(crate) use object_stream::ObjectStream;
pub(crate) use pdf_parser::XrefScan;
