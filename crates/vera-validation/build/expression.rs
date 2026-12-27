// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! Parser for the JavaScript subset used by the profiles. It writes the
//! expression as Rust source for the types in `src/expression/syntax.rs`.

use crate::model::ModelTypes;

pub fn condition(object: &str, source: &str, variables: &[&str], types: &mut ModelTypes) -> String {
    let source = format!("({source})==true");
    let (prepared, script) = insert_getters(object, &source, types);
    let mut parser = Parser::new(&script, &prepared, variables);
    let condition = match parser.parse() {
        // `true` compared with a condition is the condition itself
        Syntax::Binary("==", left, right)
            if is_condition(&left) && matches!(*right, Syntax::Boolean(true)) =>
        {
            to_condition(&left)
        }
        other => to_condition(&other),
    };
    format!("Test {{ prepared: &{prepared:?}, condition: {condition} }}")
}

pub fn term(object: &str, source: &str, variables: &[&str], types: &mut ModelTypes) -> String {
    let (prepared, script) = insert_getters(object, source, types);
    let mut parser = Parser::new(&script, &prepared, variables);
    let term = to_term(&parser.parse());
    format!("ValueExpression {{ prepared: &{prepared:?}, term: {term} }}")
}

/// `JavaScriptEvaluator.updateTest`: a property that occurs once is read where
/// it stands, one that occurs more often is read once in advance. The original
/// works on the text, so it also replaces a name inside a string literal.
fn insert_getters(object: &str, source: &str, types: &mut ModelTypes) -> (Vec<String>, String) {
    let words: Vec<&str> = source.split(|c| !is_word(c)).collect();
    let mut script = source.to_owned();
    let mut prepared = Vec::new();
    let properties = types.get(object).properties.clone();
    for property in properties {
        match words.iter().filter(|word| **word == property).count() {
            0 => continue,
            1 => {
                if let Some(start) = find_word(&script, &property) {
                    let end = start + property.len();
                    script.replace_range(start..end, &format!("obj.get{property}()"));
                }
            }
            _ => prepared.push(property.clone()),
        }
        types.mark_used(object, &property);
    }
    (prepared, script)
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn find_word(text: &str, word: &str) -> Option<usize> {
    text.match_indices(word)
        .map(|(at, _)| at)
        .find(|&at| !text[..at].ends_with(is_word) && !text[at + word.len()..].starts_with(is_word))
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Text(String),
    Regex(String),
    Name(String),
    Operator(&'static str),
    End,
}

const OPERATORS: [&str; 24] = [
    "=>", "==", "!=", "<=", ">=", "&&", "||", ">>", "<", ">", "&", "+", "-", "%", "?", ":", "(",
    ")", ".", ",", "[", "]", "{", "}",
];

fn tokenize(source: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut rest = source;
    loop {
        rest = rest.trim_start();
        let Some(first) = rest.chars().next() else {
            tokens.push(Token::End);
            return tokens;
        };
        let length = match first {
            '\'' | '"' => {
                let (text, length) = string_literal(rest, first);
                tokens.push(Token::Text(text));
                length
            }
            '/' => {
                let length = 2 + regex_length(&rest[1..]);
                tokens.push(Token::Regex(rest[1..length - 1].to_owned()));
                length
            }
            '0'..='9' => {
                let length = number_length(rest);
                let number = rest[..length].parse().expect("number literal");
                tokens.push(Token::Number(number));
                length
            }
            c if is_word(c) => {
                let length = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
                tokens.push(Token::Name(rest[..length].to_owned()));
                length
            }
            _ => {
                let operator = OPERATORS
                    .into_iter()
                    .find(|operator| rest.starts_with(operator))
                    .unwrap_or_else(|| panic!("unexpected character at: {rest}"));
                tokens.push(Token::Operator(operator));
                operator.len()
            }
        };
        rest = &rest[length..];
    }
}

fn string_literal(source: &str, quote: char) -> (String, usize) {
    let mut text = String::new();
    let mut chars = source.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        if c == quote {
            return (text, at + 1);
        }
        if c != '\\' {
            text.push(c);
            continue;
        }
        assert_eq!(chars.next().map(|(_, c)| c), Some('u'), "escape sequence");
        let digits: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
        let code = u32::from_str_radix(&digits, 16).expect("hex digits");
        text.push(char::from_u32(code).expect("character"));
    }
    panic!("unterminated string: {source}");
}

fn regex_length(source: &str) -> usize {
    let mut escaped = false;
    source
        .find(|c| {
            let end = c == '/' && !escaped;
            escaped = c == '\\' && !escaped;
            end
        })
        .expect("end of regular expression")
}

fn number_length(source: &str) -> usize {
    let mut previous = ' ';
    source
        .find(|c: char| {
            let part = c.is_ascii_digit()
                || matches!(c, '.' | 'e')
                || (matches!(c, '+' | '-') && previous == 'e');
            previous = c;
            !part
        })
        .unwrap_or(source.len())
}

#[derive(Debug)]
enum Syntax {
    Null,
    Boolean(bool),
    Number(f64),
    Text(String),
    Property(String),
    Prepared(usize),
    Variable(String),
    Element,
    Binary(&'static str, Box<Syntax>, Box<Syntax>),
    Conditional(Box<Syntax>, Box<Syntax>, Box<Syntax>),
    Absolute(Box<Syntax>),
    Length(Box<Syntax>),
    IndexOf(Box<Syntax>, String),
    Search(Box<Syntax>, String),
    Matches(String, Box<Syntax>),
    /// `split(separator).filter(elem => condition)`
    Filter(Box<Syntax>, String, Box<Syntax>),
    FilterLength(Box<Syntax>),
    FilterText(Box<Syntax>),
}

const PRECEDENCE: [&[&str]; 8] = [
    &["||"],
    &["&&"],
    &["&"],
    &["==", "!="],
    &["<", ">", "<=", ">="],
    &[">>"],
    &["+", "-"],
    &["%"],
];

struct Parser<'a> {
    tokens: Vec<Token>,
    at: usize,
    prepared: &'a [String],
    variables: &'a [&'a str],
    element: Option<String>,
}

impl<'a> Parser<'a> {
    fn new(source: &str, prepared: &'a [String], variables: &'a [&'a str]) -> Self {
        Parser {
            tokens: tokenize(source),
            at: 0,
            prepared,
            variables,
            element: None,
        }
    }

    fn parse(&mut self) -> Syntax {
        let syntax = self.conditional();
        assert_eq!(*self.peek(), Token::End, "trailing input");
        syntax
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.at]
    }

    fn next(&mut self) -> Token {
        self.at += 1;
        self.tokens[self.at - 1].clone()
    }

    fn accept(&mut self, operator: &str) -> bool {
        let found = matches!(self.peek(), Token::Operator(o) if *o == operator);
        self.at += usize::from(found);
        found
    }

    fn expect(&mut self, operator: &str) {
        assert!(
            self.accept(operator),
            "expected {operator}, found {:?}",
            self.peek()
        );
    }

    fn name(&mut self) -> String {
        match self.next() {
            Token::Name(name) => name,
            other => panic!("expected a name, found {other:?}"),
        }
    }

    fn conditional(&mut self) -> Syntax {
        let condition = self.binary(0);
        if !self.accept("?") {
            return condition;
        }
        let then = self.conditional();
        self.expect(":");
        let otherwise = self.conditional();
        Syntax::Conditional(condition.into(), then.into(), otherwise.into())
    }

    fn binary(&mut self, level: usize) -> Syntax {
        let Some(operators) = PRECEDENCE.get(level) else {
            return self.unary();
        };
        let mut left = self.binary(level + 1);
        while let Token::Operator(found) = *self.peek() {
            if !operators.contains(&found) {
                break;
            }
            self.at += 1;
            let right = self.binary(level + 1);
            left = Syntax::Binary(found, left.into(), right.into());
        }
        left
    }

    fn unary(&mut self) -> Syntax {
        if !self.accept("-") {
            return self.postfix();
        }
        match self.postfix() {
            Syntax::Number(number) => Syntax::Number(-number),
            other => panic!("negation of {other:?}"),
        }
    }

    fn postfix(&mut self) -> Syntax {
        let mut syntax = self.primary();
        while self.accept(".") {
            let method = self.name();
            if let filter @ Syntax::Filter(..) = syntax {
                syntax = if method == "length" {
                    Syntax::FilterLength(filter.into())
                } else {
                    assert_eq!(method, "toString");
                    self.expect("(");
                    self.expect(")");
                    Syntax::FilterText(filter.into())
                };
                continue;
            }
            self.expect("(");
            syntax = match method.as_str() {
                "length" => Syntax::Length(syntax.into()),
                "indexOf" => Syntax::IndexOf(syntax.into(), self.text()),
                "search" => Syntax::Search(syntax.into(), self.regex()),
                "split" => {
                    let separator = self.text();
                    self.expect(")");
                    self.expect(".");
                    assert_eq!(self.name(), "filter");
                    self.expect("(");
                    self.element = Some(self.name());
                    self.expect("=>");
                    let condition = self.conditional();
                    self.element = None;
                    Syntax::Filter(syntax.into(), separator, condition.into())
                }
                _ => panic!("unknown method {method}"),
            };
            self.expect(")");
        }
        syntax
    }

    fn text(&mut self) -> String {
        match self.next() {
            Token::Text(text) => text,
            other => panic!("expected a string, found {other:?}"),
        }
    }

    fn regex(&mut self) -> String {
        match self.next() {
            Token::Regex(regex) => regex,
            other => panic!("expected a regular expression, found {other:?}"),
        }
    }

    fn primary(&mut self) -> Syntax {
        match self.next() {
            Token::Number(number) => Syntax::Number(number),
            Token::Text(text) => Syntax::Text(text),
            Token::Regex(regex) => {
                self.expect(".");
                assert_eq!(self.name(), "test");
                self.expect("(");
                let subject = self.conditional();
                self.expect(")");
                Syntax::Matches(regex, subject.into())
            }
            Token::Operator("(") => {
                let inner = self.conditional();
                self.expect(")");
                inner
            }
            Token::Name(name) => self.named(&name),
            other => panic!("unexpected {other:?}"),
        }
    }

    fn named(&mut self, name: &str) -> Syntax {
        match name {
            "null" => return Syntax::Null,
            "true" => return Syntax::Boolean(true),
            "false" => return Syntax::Boolean(false),
            "Math" => {
                self.expect(".");
                assert_eq!(self.name(), "abs");
                self.expect("(");
                let value = self.conditional();
                self.expect(")");
                return Syntax::Absolute(value.into());
            }
            "obj" => {
                self.expect(".");
                let getter = self.name();
                self.expect("(");
                self.expect(")");
                return Syntax::Property(getter.strip_prefix("get").expect("getter").to_owned());
            }
            _ => {}
        }
        if self.element.as_deref() == Some(name) {
            return Syntax::Element;
        }
        if let Some(index) = self.prepared.iter().position(|p| p == name) {
            return Syntax::Prepared(index);
        }
        assert!(
            self.variables.contains(&name),
            "{name} is neither a property nor a variable"
        );
        Syntax::Variable(name.to_owned())
    }
}

fn is_condition(syntax: &Syntax) -> bool {
    match syntax {
        Syntax::Boolean(_) | Syntax::Matches(..) => true,
        Syntax::Binary(operator, ..) => !matches!(*operator, "+" | "-" | "%" | "&" | ">>"),
        Syntax::Conditional(_, then, otherwise) => is_condition(then) && is_condition(otherwise),
        _ => false,
    }
}

fn to_condition(syntax: &Syntax) -> String {
    match syntax {
        Syntax::Boolean(value) => format!("Condition::Literal({value})"),
        Syntax::Matches(regex, subject) => format!(
            "Condition::Matches(Pattern::{}, {})",
            pattern(regex),
            to_term(subject)
        ),
        Syntax::Conditional(condition, then, otherwise) => format!(
            "Condition::Conditional(&[{}, {}, {}])",
            to_condition(condition),
            to_condition(then),
            to_condition(otherwise)
        ),
        Syntax::Binary(operator @ ("&&" | "||"), ..) => {
            let name = if *operator == "&&" { "And" } else { "Or" };
            let mut operands = Vec::new();
            flatten(operator, syntax, &mut operands);
            format!("Condition::{name}(&[{}])", operands.join(", "))
        }
        Syntax::Binary(operator, left, right) => {
            let name = match *operator {
                "==" => "Equal",
                "!=" => "NotEqual",
                "<" => "Less",
                "<=" => "LessOrEqual",
                ">" => "Greater",
                ">=" => "GreaterOrEqual",
                _ => panic!("{operator} used as a condition"),
            };
            format!(
                "Condition::Compare(Comparison::{name}, {}, {})",
                to_term(left),
                to_term(right)
            )
        }
        other => panic!("not a condition: {other:?}"),
    }
}

fn flatten(operator: &str, syntax: &Syntax, operands: &mut Vec<String>) {
    match syntax {
        Syntax::Binary(found, left, right) if *found == operator => {
            flatten(operator, left, operands);
            flatten(operator, right, operands);
        }
        other => operands.push(to_condition(other)),
    }
}

fn to_term(syntax: &Syntax) -> String {
    match syntax {
        Syntax::Null => "Term::Null".to_owned(),
        Syntax::Boolean(value) => format!("Term::Boolean({value})"),
        Syntax::Number(value) => format!("Term::Number({value:?}f64)"),
        Syntax::Text(value) => format!("Term::Text({value:?})"),
        Syntax::Property(name) => format!("Term::Property({name:?})"),
        Syntax::Prepared(index) => format!("Term::Prepared({index})"),
        Syntax::Variable(name) => format!("Term::Variable({name:?})"),
        Syntax::Element => "Term::Element".to_owned(),
        Syntax::Conditional(condition, then, otherwise) => format!(
            "Term::Conditional(&{}, &[{}, {}])",
            to_condition(condition),
            to_term(then),
            to_term(otherwise)
        ),
        Syntax::Binary(operator, left, right) => {
            let name = match *operator {
                "+" => "Add",
                "-" => "Subtract",
                "%" => "Remainder",
                "&" => "BitAnd",
                ">>" => "ShiftRight",
                _ => panic!("{operator} used as a value"),
            };
            if *operator == "+" {
                assert!(
                    matches!(**right, Syntax::Number(_))
                        && matches!(**left, Syntax::Binary("-", ..)),
                    "only numbers are added"
                );
            }
            format!(
                "Term::Arithmetic(Arithmetic::{name}, &[{}, {}])",
                to_term(left),
                to_term(right)
            )
        }
        Syntax::Absolute(value) => format!("Term::Absolute(&{})", to_term(value)),
        Syntax::Length(value) => format!("Term::Length(&{})", to_term(value)),
        Syntax::IndexOf(value, part) => format!("Term::IndexOf(&{}, {part:?})", to_term(value)),
        Syntax::Search(value, regex) => {
            format!(
                "Term::Search(&{}, Pattern::{})",
                to_term(value),
                pattern(regex)
            )
        }
        Syntax::FilterLength(filter) => format!("Term::FilterLength(&{})", to_filter(filter)),
        Syntax::FilterText(filter) => format!("Term::FilterText(&{})", to_filter(filter)),
        Syntax::Matches(..) | Syntax::Filter(..) => panic!("not a value: {syntax:?}"),
    }
}

fn to_filter(syntax: &Syntax) -> String {
    let Syntax::Filter(value, separator, condition) = syntax else {
        panic!("not a filter: {syntax:?}");
    };
    let mut chars = separator.chars();
    let (Some(separator), None) = (chars.next(), chars.next()) else {
        panic!("separator {separator:?}");
    };
    format!(
        "Filter {{ value: {}, separator: {separator:?}, condition: {} }}",
        to_term(value),
        to_condition(condition)
    )
}

fn pattern(regex: &str) -> &'static str {
    match regex {
        r"%PDF-\d\.\d" => "AnyPdfHeader",
        r"^%PDF-1\.[0-7]$" => "Pdf1Header",
        r"^%PDF-2\.[0-9]$" => "Pdf2Header",
        r"^2\.[0-9]$" => "Pdf2Version",
        "^[a-zA-Z]{1,8}(-[a-zA-Z0-9]{1,8})*$" => "LanguageTag",
        "^[a-zA-Z]{1,8}(-[a-zA-Z]{1,8})*$" => "LettersOnlyLanguageTag",
        r"^[-\w+\.]+\/[-\w+\.]+$" => "MediaType",
        r"[A-Z]{6}\+" => "SubsetPrefix",
        _ => panic!("no matcher for the regular expression {regex}"),
    }
}
