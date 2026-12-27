// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Tells whether `XPath.compile` of JDK 11 accepts an expression. The rules were measured
//! and differ from XPath 1.0 in several places.

use vera_parser::java::parse_digit;

use super::letters::is_letter;

const MAX_OPERATORS: usize = 100;
const MAX_GROUPS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XPathError {
    Invalid,
    /// The JDK fails with a NullPointerException, which ends the validation.
    Crash,
    /// The result of the JDK depends on details that this check does not follow.
    Unknown,
}

pub fn check_xpath(expression: &str) -> Result<(), XPathError> {
    let mut parser = Parser {
        tokens: tokenize(expression).ok_or(XPathError::Invalid)?,
        position: 0,
    };
    let findings = parser.expression()?;
    if parser.position < parser.tokens.len() {
        return Err(XPathError::Invalid);
    }
    match findings {
        // The JDK stops at the first problem of its second pass.
        Findings {
            is_invalid: true,
            crashes: true,
            ..
        } => Err(XPathError::Unknown),
        Findings {
            is_invalid: true, ..
        } => Err(XPathError::Invalid),
        Findings {
            may_overflow: true, ..
        } => Err(XPathError::Unknown),
        Findings { crashes: true, .. } => Err(XPathError::Crash),
        _ => Ok(()),
    }
}

/// What the second pass of the JDK, which translates the parsed expression, runs into.
#[derive(Clone, Copy, Default)]
struct Findings {
    is_invalid: bool,
    crashes: bool,
    /// The JDK reports a stack overflow as an error for some of these expressions, depending on
    /// the numbers in its internal representation: "a|b[not(c=1)]/d" but not "a-b[not(c=1)]/d".
    may_overflow: bool,
    has_equality: bool,
    has_nested_equality: bool,
}

impl Findings {
    fn merge(self, other: Findings) -> Findings {
        Findings {
            is_invalid: self.is_invalid || other.is_invalid,
            crashes: self.crashes || other.crashes,
            may_overflow: self.may_overflow || other.may_overflow,
            has_equality: self.has_equality || other.has_equality,
            has_nested_equality: self.has_nested_equality || other.has_nested_equality,
        }
    }

    /// The findings of an expression that contains this one.
    fn nested(self) -> Findings {
        Findings {
            has_nested_equality: self.has_equality,
            ..self
        }
    }
}

/// Counts operators and groups for the limits of the JDK.
struct Counter {
    operators: usize,
    groups: usize,
    after_operator: bool,
    /// Set by "::". The next "*" or "(" is then not an operator.
    in_axis_step: bool,
}

impl Counter {
    fn operator(&mut self) {
        self.operators += 1;
        self.after_operator = true;
    }
}

/// None for an expression that the lexer refuses.
fn tokenize(expression: &str) -> Option<Vec<&str>> {
    let mut tokens = Vec::new();
    let mut counter = Counter {
        operators: 0,
        groups: 0,
        after_operator: true,
        in_axis_step: false,
    };
    let mut word = Word::default();
    let mut previous = None;
    let mut chars = expression.char_indices();
    while let Some((index, c)) = chars.next() {
        let end = index + c.len_utf8();
        match c {
            ' ' | '\t' | '\n' | '\r' => {
                let text = expression.get(word.start..index).unwrap_or_default();
                if word.is_open && matches!(text, "and" | "or" | "div" | "mod" | "quo" | "..") {
                    counter.operator();
                }
                word.finish(expression, index, &mut tokens)?;
            }
            '"' | '\'' => {
                word.finish(expression, index, &mut tokens)?;
                let (last, _) = chars.find(|&(_, quote)| quote == c)?;
                tokens.push(expression.get(index..=last)?);
                counter.after_operator = false;
            }
            // part of a name; after an integer it is an operator
            '-' if word.is_open && !word.is_digits => {}
            '(' | ')' | '[' | ']' | '|' | '/' | '*' | '+' | '-' | '=' | ',' | '\\' | '^' | '!'
            | '$' | '<' | '>' | '@' => {
                word.finish(expression, index, &mut tokens)?;
                tokens.push(expression.get(index..end)?);
                match c {
                    ')' | ']' | ',' => {}
                    '(' if counter.after_operator => {
                        counter.operator();
                        counter.groups += 1;
                    }
                    '(' | '*' if counter.in_axis_step => {
                        counter.in_axis_step = false;
                        counter.after_operator = false;
                    }
                    '=' if matches!(previous, Some('!' | '<' | '>' | '=')) => {
                        counter.after_operator = true;
                    }
                    '/' if previous == Some('/') => counter.after_operator = true,
                    '(' | '*' | '=' | '!' | '<' | '>' => counter.operator(),
                    _ => {
                        counter.operator();
                        counter.in_axis_step = false;
                    }
                }
            }
            // at the start of an expression "::" is an empty prefix instead of an axis
            ':' if word.is_open && previous == Some(':') && index > 1 => {
                let text = expression.get(word.start..index - 1)?;
                if !text.is_empty() {
                    tokens.push(text);
                }
                tokens.push("::");
                word = Word::default();
                counter.operator();
                counter.after_operator = false;
                counter.in_axis_step = true;
            }
            _ => {
                if !word.is_open {
                    word = Word {
                        is_open: true,
                        start: index,
                        colon: None,
                        is_digits: true,
                        has_decimal_point: false,
                    };
                }
                counter.after_operator &= matches!(c, '.') && previous == Some('.');
                match c {
                    ':' => {
                        word.colon = Some(index);
                        word.is_digits = false;
                    }
                    '.' if word.is_digits && word.start < index => {
                        word.is_digits = false;
                        word.has_decimal_point = true;
                    }
                    '.' => {
                        if previous != Some('.') || word.has_decimal_point {
                            counter.operator();
                        }
                        word.is_digits = false;
                        word.has_decimal_point = false;
                    }
                    _ => word.is_digits &= is_digit(c),
                }
            }
        }
        previous = Some(c);
        if counter.operators > MAX_OPERATORS || counter.groups > MAX_GROUPS {
            return None;
        }
    }
    word.finish(expression, expression.len(), &mut tokens)?;
    Some(tokens)
}

/// A name or number that the lexer is reading.
#[derive(Default)]
struct Word {
    is_open: bool,
    start: usize,
    /// Position of the last colon.
    colon: Option<usize>,
    is_digits: bool,
    /// The word is a number and its last special character was the decimal point.
    has_decimal_point: bool,
}

impl Word {
    /// Splits "a:b" into three tokens. None if the prefix is missing.
    fn finish<'a>(
        &mut self,
        expression: &'a str,
        end: usize,
        tokens: &mut Vec<&'a str>,
    ) -> Option<()> {
        let word = std::mem::take(self);
        if !word.is_open {
            return Some(());
        }
        let Some(colon) = word.colon else {
            tokens.push(expression.get(word.start..end)?);
            return Some(());
        };
        if colon == word.start {
            return None;
        }
        tokens.push(expression.get(word.start..colon)?);
        tokens.push(":");
        if colon + 1 < end {
            tokens.push(expression.get(colon + 1..end)?);
        }
        Some(())
    }
}

fn is_digit(c: char) -> bool {
    u16::try_from(u32::from(c)).is_ok_and(|unit| parse_digit(unit).is_some())
}

/// Recursive descent over the tokens. The limit for operators also limits the depth.
struct Parser<'a> {
    tokens: Vec<&'a str>,
    position: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self, offset: usize) -> Option<&'a str> {
        self.tokens.get(self.position + offset).copied()
    }

    fn token(&self) -> Result<&'a str, XPathError> {
        self.peek(0).ok_or(XPathError::Invalid)
    }

    fn accept(&mut self, token: &str) -> bool {
        let found = self.peek(0) == Some(token);
        if found {
            self.position += 1;
        }
        found
    }

    fn expect(&mut self, token: &str) -> Result<(), XPathError> {
        self.accept(token).then_some(()).ok_or(XPathError::Invalid)
    }

    fn expression(&mut self) -> Result<Findings, XPathError> {
        self.binary(0)
    }

    /// Operators from "or" down to the multiplicative ones.
    fn binary(&mut self, level: usize) -> Result<Findings, XPathError> {
        if level > 5 {
            return self.unary();
        }
        let mut findings = self.binary(level + 1)?;
        while let Some(operator) = self.operator(level) {
            findings = findings.merge(self.binary(level + 1)?).nested();
            findings.has_equality |= matches!(operator, Operator::Equality);
            // "quo" is a leftover in the JDK, which parses it and then does not know it.
            findings.is_invalid |= matches!(operator, Operator::Quo);
        }
        Ok(findings)
    }

    fn operator(&mut self, level: usize) -> Option<Operator> {
        let token = self.peek(0)?;
        let found = match level {
            0 => token == "or",
            1 => token == "and",
            2 => token == "=" || (token == "!" && self.peek(1) == Some("=")),
            3 => matches!(token, "<" | ">"),
            4 => matches!(token, "+" | "-"),
            _ => matches!(token, "*" | "div" | "mod" | "quo"),
        };
        if !found {
            return None;
        }
        self.position += 1;
        let has_equals_sign = matches!(token, "!" | "<" | ">") && self.accept("=");
        Some(match token {
            "=" => Operator::Equality,
            "<" if has_equals_sign => Operator::Equality,
            "quo" => Operator::Quo,
            _ => Operator::Other,
        })
    }

    fn unary(&mut self) -> Result<Findings, XPathError> {
        let is_negative = self.accept("-");
        let mut operand = self.path()?;
        let mut findings = operand.findings;
        let mut is_union = false;
        while self.accept("|") {
            let is_ignored = operand.is_constant;
            operand = self.path()?;
            // The second pass ignores all operands after a number or a literal.
            operand.is_constant |= is_ignored;
            if !is_ignored {
                findings = findings.merge(operand.findings);
            }
            is_union = true;
        }
        Ok(if is_negative || is_union {
            findings.nested()
        } else {
            findings
        })
    }

    fn path(&mut self) -> Result<Operand, XPathError> {
        let is_first = self.position == 0;
        let token = self.token()?;
        let is_constant = token.starts_with(['"', '\'']) || is_number_start(token);
        let primary = if is_constant {
            if is_number_start(token) && !is_number(token) {
                return Err(XPathError::Invalid);
            }
            self.position += 1;
            Findings::default()
        } else if self.accept("$") {
            self.variable();
            Findings::default()
        } else if self.accept("(") {
            let findings = self.expression()?;
            self.expect(")")?;
            findings.nested()
        } else if self.is_function_call() {
            self.function_call()?
        } else {
            return Ok(Operand {
                findings: self.location_path(is_first)?,
                is_constant: false,
            });
        };
        let has_filter = matches!(self.peek(0), Some("[" | "/"));
        let mut findings = self.predicates()?;
        if self.accept("/") {
            self.accept("/");
            findings.may_overflow |= findings.has_nested_equality && !is_first;
            findings = findings.merge(self.relative_path(is_first)?);
        }
        findings = findings.nested().merge(primary);
        if is_constant && has_filter {
            findings = Findings {
                is_invalid: true,
                ..Findings::default()
            };
        }
        Ok(Operand {
            findings,
            is_constant: is_constant && !has_filter,
        })
    }

    /// Any token can be the name of a variable, and it can be missing.
    fn variable(&mut self) {
        self.skip();
        if self.accept(":") {
            self.skip();
        }
    }

    fn skip(&mut self) {
        self.position = self.tokens.len().min(self.position + 1);
    }

    fn is_function_call(&self) -> bool {
        match self.peek(1) {
            Some("(") => !self.peek(0).is_some_and(is_node_type),
            Some(":") => self.peek(3) == Some("("),
            _ => false,
        }
    }

    fn function_call(&mut self) -> Result<Findings, XPathError> {
        let name = self.token()?;
        let arity = if self.peek(1) == Some(":") {
            // The JDK does not check whether an extension function exists.
            self.position += 3;
            Arity::Between(0, usize::MAX)
        } else {
            self.position += 1;
            function_arity(name).ok_or(XPathError::Invalid)?
        };
        self.expect("(")?;
        let mut arguments = 0;
        let mut findings = Findings::default();
        if !self.accept(")") {
            loop {
                findings = findings.merge(self.expression()?);
                arguments += 1;
                if !self.accept(",") {
                    break;
                }
            }
            self.expect(")")?;
        }
        findings = findings.nested();
        match arity {
            Arity::NotImplemented => {
                findings.is_invalid = false;
                findings.crashes = true;
            }
            Arity::Between(min, max) => findings.is_invalid |= arguments < min || arguments > max,
        }
        Ok(findings)
    }

    fn location_path(&mut self, is_first: bool) -> Result<Findings, XPathError> {
        if self.accept("/") && !self.accept("/") && !self.is_step() {
            return Ok(Findings::default());
        }
        self.relative_path(is_first)
    }

    /// `is_first` is set for a path at the start of the whole expression.
    fn relative_path(&mut self, is_first: bool) -> Result<Findings, XPathError> {
        let mut findings = self.step()?;
        while self.accept("/") {
            self.accept("/");
            findings.may_overflow |= findings.has_nested_equality && !is_first;
            findings = findings.merge(self.step()?);
        }
        Ok(findings.nested())
    }

    fn is_step(&self) -> bool {
        self.peek(0)
            .is_some_and(|token| matches!(token, "." | ".." | "@") || is_name_start(token))
    }

    fn step(&mut self) -> Result<Findings, XPathError> {
        if self.accept(".") {
            return if self.peek(0) == Some("[") {
                Err(XPathError::Invalid)
            } else {
                Ok(Findings::default())
            };
        }
        if self.accept("..") {
            return Ok(Findings::default());
        }
        if !self.accept("@") && self.peek(1) == Some("::") {
            if !self.peek(0).is_some_and(is_axis) {
                return Err(XPathError::Invalid);
            }
            self.position += 2;
        }
        self.node_test()?;
        self.predicates()
    }

    fn node_test(&mut self) -> Result<(), XPathError> {
        let name = self.name()?;
        if self.accept("(") {
            if name != "*" && !is_node_type(name) {
                return Err(XPathError::Invalid);
            }
            if name == "processing-instruction" {
                let argument = self.peek(0).ok_or(XPathError::Crash)?;
                if argument.starts_with(['"', '\'']) {
                    self.position += 1;
                }
            }
            return self.expect(")");
        }
        if self.accept(":") {
            self.name()?;
        }
        Ok(())
    }

    fn name(&mut self) -> Result<&'a str, XPathError> {
        let token = self.token()?;
        if !is_name_start(token) {
            return Err(XPathError::Invalid);
        }
        self.position += 1;
        Ok(token)
    }

    /// The findings are those of the predicates themselves, not nested in anything.
    fn predicates(&mut self) -> Result<Findings, XPathError> {
        let mut findings = Findings::default();
        while self.accept("[") {
            findings = findings.merge(self.expression()?);
            self.expect("]")?;
        }
        Ok(findings)
    }
}

enum Operator {
    /// "=" or "<="
    Equality,
    Quo,
    Other,
}

/// An operand of "|".
struct Operand {
    findings: Findings,
    /// A number or a literal.
    is_constant: bool,
}

enum Arity {
    Between(usize, usize),
    /// `key()` has a name and no implementation in the JDK.
    NotImplemented,
}

fn function_arity(name: &str) -> Option<Arity> {
    Some(match name {
        "last" | "position" | "true" | "false" | "current" | "here" => Arity::Between(0, 0),
        "local-name" | "namespace-uri" | "name" | "generate-id" | "number" | "string"
        | "normalize-space" | "string-length" => Arity::Between(0, 1),
        "count"
        | "id"
        | "not"
        | "boolean"
        | "floor"
        | "ceiling"
        | "round"
        | "sum"
        | "system-property"
        | "lang"
        | "function-available"
        | "element-available"
        | "unparsed-entity-uri" => Arity::Between(1, 1),
        "starts-with" | "contains" | "substring-before" | "substring-after" => Arity::Between(2, 2),
        "substring" => Arity::Between(2, 3),
        "translate" => Arity::Between(3, 3),
        "concat" => Arity::Between(2, usize::MAX),
        "key" => Arity::NotImplemented,
        _ => return None,
    })
}

fn is_node_type(token: &str) -> bool {
    matches!(
        token,
        "comment" | "text" | "processing-instruction" | "node"
    )
}

fn is_axis(token: &str) -> bool {
    matches!(
        token,
        "ancestor"
            | "ancestor-or-self"
            | "attribute"
            | "child"
            | "descendant"
            | "descendant-or-self"
            | "following"
            | "following-sibling"
            | "namespace"
            | "parent"
            | "preceding"
            | "preceding-sibling"
            | "self"
    )
}

fn is_name_start(token: &str) -> bool {
    token
        .chars()
        .next()
        .is_some_and(|c| matches!(c, '*' | '_') || is_letter(c))
}

fn is_number_start(token: &str) -> bool {
    let mut chars = token.chars();
    match chars.next() {
        Some('.') => chars.next().is_some_and(is_digit),
        Some(c) => is_digit(c),
        None => false,
    }
}

/// What `Double.valueOf` reads, but no exponent and no hexadecimal digit "e".
fn is_number(token: &str) -> bool {
    let number = token.strip_suffix(['d', 'D', 'f', 'F']).unwrap_or(token);
    let Some(hexadecimal) = token.strip_prefix("0x").or(token.strip_prefix("0X")) else {
        return is_decimal(number, |byte| byte.is_ascii_digit());
    };
    let Some((significand, exponent)) = hexadecimal.split_once(['p', 'P']) else {
        return false;
    };
    let exponent = exponent
        .strip_suffix(['d', 'D', 'f', 'F'])
        .unwrap_or(exponent);
    let exponent = exponent.strip_prefix('-').unwrap_or(exponent);
    is_decimal(significand, |byte| {
        byte.is_ascii_hexdigit() && !matches!(byte, b'e' | b'E')
    }) && !exponent.is_empty()
        && exponent.bytes().all(|byte| byte.is_ascii_digit())
}

/// Digits with at most one point.
fn is_decimal(text: &str, is_digit: fn(u8) -> bool) -> bool {
    let mut points = 0;
    let mut digits = 0;
    for byte in text.bytes() {
        match byte {
            b'.' => points += 1,
            _ if is_digit(byte) => digits += 1,
            _ => return false,
        }
    }
    points <= 1 && digits > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn does_not_guess_which_of_two_errors_comes_first() {
        for expression in ["a|b[not(c=1)]/d", "key(1)|not()"] {
            assert_eq!(check_xpath(expression), Err(XPathError::Unknown));
        }
    }
}
