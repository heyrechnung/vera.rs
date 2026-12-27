// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/pdfa/validation/validators/JavaScriptEvaluator.java
//! Evaluates rule expressions with the JavaScript semantics of the original.

mod convert;
mod pattern;
mod syntax;

use std::rc::Rc;

use vera_parser::Error;

use crate::model::{ModelError, ModelObject, ModelResult, Value};
use convert::{compare, to_int32, to_number, to_text};
pub(crate) use pattern::Pattern;
pub(crate) use syntax::{Arithmetic, Comparison, Condition, Filter, Term};
pub use syntax::{Test, ValueExpression};

/// Values of the profile variables during a run.
#[derive(Debug, Default)]
pub struct Variables {
    /// `Err` holds the reason why the value is unknown.
    values: Vec<(&'static str, Result<Value, &'static str>)>,
}

impl Variables {
    pub fn set(&mut self, name: &'static str, value: Result<Value, &'static str>) {
        match self.values.iter_mut().find(|(n, _)| *n == name) {
            Some((_, old)) => *old = value,
            None => self.values.push((name, value)),
        }
    }

    fn get(&self, name: &str) -> ModelResult<Value> {
        match self.values.iter().find(|(n, _)| *n == name) {
            Some((_, value)) => value.clone().map_err(ModelError::Unsupported),
            None => Ok(Value::Null),
        }
    }
}

impl Test {
    pub fn evaluate<C>(
        &self,
        object: &dyn ModelObject<C>,
        context: &mut C,
        variables: &Variables,
    ) -> ModelResult<bool> {
        Evaluation::start(self.prepared, object, context, variables)?.condition(&self.condition)
    }
}

impl ValueExpression {
    pub fn evaluate<C>(
        &self,
        object: &dyn ModelObject<C>,
        context: &mut C,
        variables: &Variables,
    ) -> ModelResult<Value> {
        Evaluation::start(self.prepared, object, context, variables)?.term(&self.term)
    }
}

/// Text of an error argument; `None` is Java's null.
/// `JavaScriptEvaluator.getErrorArgumentResult`
pub fn argument_text(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::Real(number) if (number - number.floor()).abs() < 1.0e-7 => {
            Some((*number as i32).to_string())
        }
        Value::String(text) if text.is_empty() || &**text == "null" => Some(format!("\"{text}\"")),
        _ => Some(to_text(value)),
    }
}

struct Evaluation<'a, C> {
    object: &'a dyn ModelObject<C>,
    context: &'a mut C,
    variables: &'a Variables,
    prepared: Vec<Value>,
    element: Value,
}

impl<'a, C> Evaluation<'a, C> {
    fn start(
        prepared: &[&str],
        object: &'a dyn ModelObject<C>,
        context: &'a mut C,
        variables: &'a Variables,
    ) -> ModelResult<Self> {
        let prepared = prepared
            .iter()
            .map(|name| object.property(name, context))
            .collect::<ModelResult<_>>()?;
        Ok(Evaluation {
            object,
            context,
            variables,
            prepared,
            element: Value::Null,
        })
    }

    fn condition(&mut self, condition: &Condition) -> ModelResult<bool> {
        match condition {
            Condition::Literal(value) => Ok(*value),
            Condition::And(operands) => {
                for operand in *operands {
                    if !self.condition(operand)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Condition::Or(operands) => {
                for operand in *operands {
                    if self.condition(operand)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Condition::Conditional([condition, then, otherwise]) => {
                if self.condition(condition)? {
                    self.condition(then)
                } else {
                    self.condition(otherwise)
                }
            }
            Condition::Compare(comparison, left, right) => {
                let left = self.term(left)?;
                let right = self.term(right)?;
                Ok(compare(*comparison, &left, &right))
            }
            Condition::Matches(pattern, subject) => {
                // a missing value is matched as the text "null"
                Ok(pattern.matches(&to_text(&self.term(subject)?)))
            }
        }
    }

    fn term(&mut self, term: &Term) -> ModelResult<Value> {
        Ok(match term {
            Term::Null => Value::Null,
            Term::Boolean(value) => Value::Boolean(*value),
            Term::Number(value) => Value::Real(*value),
            Term::Text(value) => Value::String(Rc::from(*value)),
            Term::Property(name) => self.object.property(name, self.context)?,
            Term::Prepared(index) => self.prepared.get(*index).cloned().unwrap_or(Value::Null),
            Term::Variable(name) => self.variables.get(name)?,
            Term::Element => self.element.clone(),
            Term::Conditional(condition, [then, otherwise]) => {
                if self.condition(condition)? {
                    self.term(then)?
                } else {
                    self.term(otherwise)?
                }
            }
            Term::Arithmetic(operator, [left, right]) => {
                let left = to_number(&self.term(left)?);
                let right = to_number(&self.term(right)?);
                Value::Real(calculate(*operator, left, right))
            }
            Term::Absolute(value) => Value::Real(to_number(&self.term(value)?).abs()),
            Term::Length(value) => {
                let text = self.text(value, "length")?;
                Value::Integer(utf16_length(&text))
            }
            Term::IndexOf(value, part) => {
                let text = self.text(value, "indexOf")?;
                Value::Integer(utf16_index(&text, text.find(part)))
            }
            Term::Search(value, pattern) => {
                let text = self.text(value, "search")?;
                Value::Integer(utf16_index(&text, pattern.find(&text)))
            }
            Term::FilterLength(filter) => {
                let text = self.text(&filter.value, "split")?;
                let mut count = 0;
                self.filter(filter, &text, |_| count += 1)?;
                Value::Integer(count)
            }
            Term::FilterText(filter) => {
                let text = self.text(&filter.value, "split")?;
                let mut result = String::new();
                let mut separator = "";
                self.filter(filter, &text, |element| {
                    result.push_str(separator);
                    result.push_str(element);
                    separator = ",";
                })?;
                Value::String(result.into())
            }
        })
    }

    /// The object of a string method. JavaScript throws for null and for
    /// values without that method.
    fn text(&mut self, term: &Term, method: &str) -> ModelResult<Rc<str>> {
        match self.term(term)? {
            Value::String(text) => Ok(text),
            other => Err(Error::runtime(format!(
                "Cannot call method \"{method}\" of {}",
                to_text(&other)
            ))
            .into()),
        }
    }

    /// Java's `String.split` drops empty elements at the end.
    fn filter(
        &mut self,
        filter: &Filter,
        text: &str,
        mut accept: impl FnMut(&str),
    ) -> ModelResult<()> {
        let used = if text.is_empty() {
            text
        } else {
            let used = text.trim_end_matches(filter.separator);
            if used.is_empty() {
                return Ok(());
            }
            used
        };
        for element in used.split(filter.separator) {
            self.element = Value::String(Rc::from(element));
            if self.condition(&filter.condition)? {
                accept(element);
            }
        }
        Ok(())
    }
}

fn calculate(operator: Arithmetic, left: f64, right: f64) -> f64 {
    match operator {
        Arithmetic::Add => left + right,
        Arithmetic::Subtract => left - right,
        Arithmetic::Remainder => left % right,
        Arithmetic::BitAnd => f64::from(to_int32(left) & to_int32(right)),
        Arithmetic::ShiftRight => f64::from(to_int32(left) >> (to_int32(right) & 31)),
    }
}

fn utf16_length(text: &str) -> i64 {
    text.chars().map(|c| c.len_utf16() as i64).sum()
}

fn utf16_index(text: &str, at: Option<usize>) -> i64 {
    at.and_then(|at| text.get(..at)).map_or(-1, utf16_length)
}
