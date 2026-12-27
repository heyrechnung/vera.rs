// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! Rule expressions as the build script writes them, see `build/expression.rs`.

use super::pattern::Pattern;

/// Test of a rule.
#[derive(Debug)]
pub struct Test {
    /// Properties read once before the test, in this order.
    pub(crate) prepared: &'static [&'static str],
    pub(crate) condition: Condition,
}

/// Value of an error argument or of a variable.
#[derive(Debug)]
pub struct ValueExpression {
    /// Properties read once before the evaluation, in this order.
    pub(crate) prepared: &'static [&'static str],
    pub(crate) term: Term,
}

#[derive(Debug)]
pub(crate) enum Condition {
    Literal(bool),
    And(&'static [Condition]),
    Or(&'static [Condition]),
    /// condition, then, otherwise
    Conditional(&'static [Condition; 3]),
    Compare(Comparison, Term, Term),
    Matches(Pattern, Term),
}

#[derive(Debug)]
pub(crate) enum Term {
    Null,
    Boolean(bool),
    Number(f64),
    Text(&'static str),
    /// Read where it stands.
    Property(&'static str),
    /// Index into the prepared properties.
    Prepared(usize),
    Variable(&'static str),
    /// The list element a filter looks at.
    Element,
    Conditional(&'static Condition, &'static [Term; 2]),
    Arithmetic(Arithmetic, &'static [Term; 2]),
    Absolute(&'static Term),
    Length(&'static Term),
    IndexOf(&'static Term, &'static str),
    Search(&'static Term, Pattern),
    FilterLength(&'static Filter),
    FilterText(&'static Filter),
}

/// `value.split(separator).filter(condition)`
#[derive(Debug)]
pub(crate) struct Filter {
    pub value: Term,
    pub separator: char,
    pub condition: Condition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Comparison {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arithmetic {
    Add,
    Subtract,
    Remainder,
    BitAnd,
    ShiftRight,
}
