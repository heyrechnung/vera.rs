// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/parser/FunctionParser.java

use super::base_parser::BaseParser;
use super::token::TokenType;
use crate::Result;
use crate::cos::{CosObject, Name};
use crate::limits::Memory;
use crate::source::{ByteSource, SeekableInput};

/// Estimated bytes of a token in a list that grows.
const TOKEN_BYTES: usize = 160;

/// Part of a PostScript calculator function.
#[derive(Debug, Clone)]
pub enum FunctionToken {
    /// `PSOperator`
    Operator(Name),
    /// An integer or a real.
    Number(CosObject),
}

/// `FunctionParser`: braces and anything unknown are left out. After an error
/// `tokens` holds what was read before it.
pub fn parse_function(content: ByteSource, tokens: &mut Vec<FunctionToken>) -> Result<()> {
    let memory = Memory::new(content.budget());
    let mut parser = BaseParser::new(SeekableInput::new(content));
    parser.skip_spaces(true)?;
    while parser.token().token_type != TokenType::Eof {
        parser.next_token()?;
        let token = parser.token();
        memory.budget().steps(1)?;
        memory.add(TOKEN_BYTES)?;
        tokens.push(match token.token_type {
            TokenType::Keyword if is_function_keyword(token.bytes()) => {
                FunctionToken::Operator(Name::new(token.bytes()))
            }
            TokenType::Integer => FunctionToken::Number(token.integer.into()),
            TokenType::Real => FunctionToken::Number(token.real.into()),
            _ => continue,
        });
    }
    Ok(())
}

fn is_function_keyword(word: &[u8]) -> bool {
    matches!(
        word,
        b"abs"
            | b"cvi"
            | b"floor"
            | b"mod"
            | b"sin"
            | b"add"
            | b"cvr"
            | b"idiv"
            | b"mul"
            | b"sqrt"
            | b"atan"
            | b"div"
            | b"ln"
            | b"neg"
            | b"sub"
            | b"ceiling"
            | b"exp"
            | b"log"
            | b"round"
            | b"truncate"
            | b"cos"
            | b"and"
            | b"false"
            | b"le"
            | b"not"
            | b"true"
            | b"bitshift"
            | b"ge"
            | b"lt"
            | b"or"
            | b"xor"
            | b"eq"
            | b"gt"
            | b"ne"
            | b"if"
            | b"ifelse"
            | b"copy"
            | b"exch"
            | b"pop"
            | b"dup"
            | b"index"
            | b"roll"
    )
}
