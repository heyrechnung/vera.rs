// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//
// Ported from veraPDF-parser v1.30.4: PSOperator.java, PSProcedure.java,
// PSObject.java, PSLiteralObject.java

use vera_parser::cos::Name;
use vera_parser::{Error, Result};

use super::parser::OBJECT_BYTES;
use super::{ArrayId, PsObject, PsParser};

const MAX_ARRAY_SIZE: i64 = 1 << 16;
const MAX_FOR_ITERATIONS: i64 = 10_000;

/// `PostScriptException`
fn failed(operator: &str) -> Error {
    Error::io(format!("Can't execute {operator} operator"))
}

/// `EmptyStackException`
fn empty_stack() -> Error {
    Error::runtime("Operand stack is empty")
}

fn division_by_zero() -> Error {
    Error::runtime("/ by zero")
}

impl PsParser {
    /// `PSObject.getPSObject(object).execute(...)`: runs an operator and pushes
    /// anything else.
    pub fn execute(&mut self, object: &PsObject) -> Result<()> {
        self.execute_nested(object, 0)
    }

    fn execute_nested(&mut self, object: &PsObject, depth: usize) -> Result<()> {
        self.budget().steps(1)?;
        match object {
            PsObject::Operator(operator) => self.operator(operator, depth),
            // both are empty objects in Java
            PsObject::Empty | PsObject::Mark => Ok(()),
            object => self.push(object.clone()),
        }
    }

    fn push(&mut self, object: PsObject) -> Result<()> {
        if self.stack.len() >= self.budget().limits().max_font_stack {
            return Err(Error::Limit("PostScript operand stack"));
        }
        self.stack.push(object);
        Ok(())
    }

    fn operator(&mut self, operator: &Name, depth: usize) -> Result<()> {
        match operator.as_bytes() {
            b"if" => self.op_if(depth),
            b"ifelse" => self.op_if_else(depth),
            b"for" => self.op_for(depth),
            b"dup" => {
                let object = self.stack.last().cloned().ok_or_else(empty_stack)?;
                self.push(object)
            }
            b"exch" => match self.stack.as_mut_slice() {
                [.., below, top] => {
                    std::mem::swap(below, top);
                    Ok(())
                }
                _ => Err(empty_stack()),
            },
            b"pop" => self.stack.pop().map(|_| ()).ok_or_else(empty_stack),
            b"copy" => self.op_copy(),
            b"index" => self.op_index(),
            b"roll" => self.op_roll(),
            b"clear" => {
                self.stack.clear();
                Ok(())
            }
            b"count" => self.push(PsObject::Integer(self.stack.len() as i64)),
            b"mark" => self.push(PsObject::Mark),
            // leaves the mark on the stack
            b"cleartomark" => loop {
                match self.stack.last() {
                    Some(PsObject::Mark) => return Ok(()),
                    Some(_) => self.stack.pop(),
                    None => return Err(empty_stack()),
                };
            },
            b"counttomark" => self.op_count_to_mark(),
            b"and" => self.boolean_operator("and", |a, b| a && b),
            b"or" => self.boolean_operator("or", |a, b| a || b),
            b"xor" => self.boolean_operator("xor", |a, b| a ^ b),
            b"not" => match self.stack.pop() {
                Some(PsObject::Boolean(value)) => self.push(PsObject::Boolean(!value)),
                _ => Err(failed("not")),
            },
            b"true" => self.push(PsObject::Boolean(true)),
            b"false" => self.push(PsObject::Boolean(false)),
            b"bitshift" => {
                let value = self.pop_integer("bitshift")?;
                self.push(PsObject::Integer(value >> 1))
            }
            b"abs" => self.real_operator("abs", f64::abs),
            b"neg" => self.real_operator("neg", |value| -value),
            b"sqrt" => self.real_operator("sqrt", f64::sqrt),
            b"cos" => self.real_operator("cos", f64::cos),
            b"sin" => self.real_operator("sin", f64::sin),
            b"atan" => self.real_operator("atan", f64::atan),
            b"exp" => self.real_operator("exp", f64::exp),
            b"ln" => self.real_operator("ln", f64::ln),
            b"log" => self.real_operator("log", f64::log10),
            b"cvr" => self.real_operator("cvr", |value| value),
            b"ceiling" => self.integer_operator("ceiling", |value| value.ceil() as i64),
            b"floor" => self.integer_operator("floor", |value| value.floor() as i64),
            b"round" => self.integer_operator("round", java_round),
            b"truncate" => self.integer_operator("truncate", |value| value as i64),
            b"cvi" => self.integer_operator("cvi", |value| i64::from(value as i32)),
            b"add" => self.arithmetic_operator("add", |a, b| a + b),
            b"sub" => self.arithmetic_operator("sub", |a, b| a - b),
            b"mul" => self.arithmetic_operator("mul", |a, b| a * b),
            b"div" => self.arithmetic_operator("div", |a, b| a / b),
            b"idiv" => self.division_operator("idiv", i64::wrapping_div),
            b"mod" => self.division_operator("mod", i64::wrapping_rem),
            b"eq" => self.comparison_operator("eq", java_equals),
            b"ne" => self.comparison_operator("ne", |a, b| !java_equals(a, b)),
            b"gt" => self.comparison_operator("gt", |a, b| a > b),
            b"ge" => self.comparison_operator("ge", |a, b| a >= b),
            b"lt" => self.comparison_operator("lt", |a, b| a < b),
            b"le" => self.comparison_operator("le", |a, b| a <= b),
            b"dict" => {
                self.pop_integer("dict")?;
                self.push(PsObject::Dictionary)
            }
            b"begin" => {
                self.stack.pop();
                Ok(())
            }
            b"length" => {
                let object = self.stack.pop().ok_or_else(|| failed("length"))?;
                let length = match (self.array_items(&object), object) {
                    (Some(items), _) => items.len(),
                    (None, PsObject::Dictionary) => 0,
                    _ => return Err(failed("length")),
                };
                self.push(PsObject::Integer(length as i64))
            }
            b"def" => {
                self.op_def();
                Ok(())
            }
            b"load" => self.op_load(),
            b"array" => self.op_array(),
            b"put" => self.op_put(),
            b"StandardEncoding" => {
                if matches!(self.stack.last(), Some(object) if object.is_name()
                    && object.string().as_deref() == Some("Encoding"))
                {
                    self.stack.pop();
                    self.user_dict.insert(
                        "Encoding".to_owned(),
                        PsObject::Name(Name::from("StandardEncoding")),
                    );
                }
                Ok(())
            }
            // a procedure is pushed, not executed
            _ => match self.user_dict.get(&operator.value()).cloned() {
                Some(value) => self.execute_nested(&value, depth),
                None => Ok(()),
            },
        }
    }

    fn pop_integer(&mut self, operator: &str) -> Result<i64> {
        self.stack
            .pop()
            .filter(PsObject::is_number)
            .and_then(|object| object.integer())
            .ok_or_else(|| failed(operator))
    }

    fn pop_real(&mut self, operator: &str) -> Result<f64> {
        self.stack
            .pop()
            .and_then(|object| object.real())
            .ok_or_else(|| failed(operator))
    }

    fn real_operator(&mut self, name: &str, operator: impl Fn(f64) -> f64) -> Result<()> {
        let value = self.pop_real(name)?;
        self.push(PsObject::Real(operator(value)))
    }

    fn integer_operator(&mut self, name: &str, operator: impl Fn(f64) -> i64) -> Result<()> {
        let value = self.pop_real(name)?;
        self.push(PsObject::Integer(operator(value)))
    }

    /// The operands in the order they were pushed.
    fn pop_two_reals(&mut self, operator: &str) -> Result<(f64, f64)> {
        let second = self.pop_real(operator)?;
        Ok((self.pop_real(operator)?, second))
    }

    fn arithmetic_operator(
        &mut self,
        name: &str,
        operator: impl Fn(f64, f64) -> f64,
    ) -> Result<()> {
        let (first, second) = self.pop_two_reals(name)?;
        self.push(PsObject::Real(operator(first, second)))
    }

    fn comparison_operator(
        &mut self,
        name: &str,
        operator: impl Fn(f64, f64) -> bool,
    ) -> Result<()> {
        let (first, second) = self.pop_two_reals(name)?;
        self.push(PsObject::Boolean(operator(first, second)))
    }

    fn division_operator(&mut self, name: &str, operator: impl Fn(i64, i64) -> i64) -> Result<()> {
        let divisor = self.pop_integer(name)?;
        let dividend = self.pop_integer(name)?;
        if divisor == 0 {
            return Err(division_by_zero());
        }
        self.push(PsObject::Integer(operator(dividend, divisor)))
    }

    fn boolean_operator(
        &mut self,
        name: &str,
        operator: impl Fn(bool, bool) -> bool,
    ) -> Result<()> {
        match (self.stack.pop(), self.stack.pop()) {
            (Some(PsObject::Boolean(second)), Some(PsObject::Boolean(first))) => {
                self.push(PsObject::Boolean(operator(first, second)))
            }
            _ => Err(failed(name)),
        }
    }

    fn op_copy(&mut self) -> Result<()> {
        let count = self.pop_integer("copy")?;
        let size = self.stack.len();
        if count > size as i64 {
            return Err(failed("copy"));
        }
        // the check above sees all 64 bits of the number, the copy only 32
        let start = size as i64 - i64::from(count as i32);
        let objects = usize::try_from(start)
            .ok()
            .and_then(|start| self.stack.get(start..))
            .ok_or_else(|| Error::runtime("Invalid range of operand stack"))?;
        if size + objects.len() > self.budget().limits().max_font_stack {
            return Err(Error::Limit("PostScript operand stack"));
        }
        let start = size - objects.len();
        self.stack.extend_from_within(start..);
        Ok(())
    }

    fn op_index(&mut self) -> Result<()> {
        let index = self.pop_integer("index")? as i32;
        let size = self.stack.len();
        if i64::from(index) > size as i64 {
            return Err(failed("index"));
        }
        let object = usize::try_from(size as i64 - i64::from(index) - 1)
            .ok()
            .and_then(|position| self.stack.get(position).cloned())
            .ok_or_else(|| Error::runtime("Invalid index of operand stack"))?;
        self.push(object)
    }

    fn op_roll(&mut self) -> Result<()> {
        let mut shift = self.pop_integer("roll")? as i32;
        let count = self.pop_integer("roll")? as i32;
        if shift < 0 {
            if count == 0 {
                return Err(division_by_zero());
            }
            shift = count.wrapping_sub(shift.wrapping_abs().wrapping_rem(count));
        }
        let size = self.stack.len();
        if i64::from(count) > size as i64 {
            return Err(failed("roll"));
        }
        if count == 0 {
            return Err(division_by_zero());
        }
        let split = shift.wrapping_sub(1).wrapping_rem(count);
        let Ok(count) = usize::try_from(count) else {
            // Java looks into an empty list
            return if split >= 0 {
                Err(Error::runtime("Invalid index in roll"))
            } else {
                Ok(())
            };
        };
        // the objects 0 to `split`, counted from the top, go below the others
        let moved = usize::try_from(i64::from(split) + 1)
            .map_err(|_| Error::runtime("Invalid index in roll"))?;
        self.stack[size - count..].rotate_right(moved);
        Ok(())
    }

    /// Without a mark all objects but the lowest one count.
    fn op_count_to_mark(&mut self) -> Result<()> {
        let size = self.stack.len();
        if size == 0 {
            return Ok(());
        }
        let count = self
            .stack
            .iter()
            .rev()
            .take(size - 1)
            .take_while(|object| !matches!(object, PsObject::Mark))
            .count();
        self.push(PsObject::Integer(count as i64))
    }

    fn op_def(&mut self) {
        if self.stack.len() < 2 {
            return;
        }
        if let (Some(value), Some(key)) = (self.stack.pop(), self.stack.pop())
            && let Some(key) = key.string()
        {
            self.user_dict.insert(key, value);
        }
    }

    fn op_load(&mut self) -> Result<()> {
        let key = self
            .stack
            .pop()
            .and_then(|key| key.string())
            .ok_or_else(|| failed("load"))?;
        match self.user_dict.get(&key).cloned() {
            Some(value) => self.push(value),
            None => Ok(()),
        }
    }

    fn op_array(&mut self) -> Result<()> {
        let size = self.pop_integer("array")?;
        if !(0..=MAX_ARRAY_SIZE).contains(&size) {
            return Err(failed("array"));
        }
        let size = size as usize;
        self.memory.add(size * OBJECT_BYTES)?;
        let id = self.add_array(vec![PsObject::Empty; size])?;
        self.push(PsObject::Array(id))
    }

    fn op_put(&mut self) -> Result<()> {
        if self.stack.len() < 3 {
            return Err(failed("put"));
        }
        let value = self.stack.pop().unwrap_or_default();
        let index = self.pop_integer("put")? as i32;
        let (PsObject::Array(id) | PsObject::Procedure(id)) = self.stack.pop().unwrap_or_default()
        else {
            return Err(failed("put"));
        };
        let array = self.arrays.get_mut(id.0).ok_or_else(|| failed("put"))?;
        let item = usize::try_from(index)
            .ok()
            .and_then(|index| array.items.get_mut(index))
            .ok_or_else(|| failed("put"))?;
        *item = value;
        array.modifications += 1;
        Ok(())
    }

    fn op_if(&mut self, depth: usize) -> Result<()> {
        if self.stack.len() < 2 {
            return Err(failed("if"));
        }
        match (self.stack.pop(), self.stack.pop()) {
            (Some(PsObject::Procedure(id)), Some(PsObject::Boolean(condition))) => {
                if condition {
                    self.run_conditional(id, depth)?;
                }
                Ok(())
            }
            _ => Err(failed("if")),
        }
    }

    fn op_if_else(&mut self, depth: usize) -> Result<()> {
        if self.stack.len() < 3 {
            return Err(failed("ifelse"));
        }
        match (self.stack.pop(), self.stack.pop(), self.stack.pop()) {
            (
                Some(PsObject::Procedure(otherwise)),
                Some(PsObject::Procedure(then)),
                Some(PsObject::Boolean(condition)),
            ) => self.run_conditional(if condition { then } else { otherwise }, depth),
            _ => Err(failed("ifelse")),
        }
    }

    /// `modifiedExecuteProcedure`: pushes empty items and marks, too.
    fn run_conditional(&mut self, id: ArrayId, depth: usize) -> Result<()> {
        self.run(id, depth, |parser, item, depth| match item {
            PsObject::Operator(_) => parser.execute_nested(&item, depth),
            item => parser.push(item),
        })
    }

    fn op_for(&mut self, depth: usize) -> Result<()> {
        let Some(PsObject::Procedure(procedure)) = self.stack.pop() else {
            return Err(failed("for"));
        };
        let limit = self.pop_integer("for")?;
        let increment = self.pop_integer("for")?;
        let initial = self.pop_integer("for")?;
        if increment == 0
            || (increment > 0 && initial > limit)
            || (increment < 0 && initial < limit)
        {
            return Ok(());
        }
        let iterations = limit
            .wrapping_sub(initial)
            .wrapping_div(increment)
            .wrapping_abs()
            .wrapping_add(1);
        if iterations > MAX_FOR_ITERATIONS {
            return Err(failed("for"));
        }
        let mut value = initial;
        while if increment > 0 {
            value <= limit
        } else {
            value >= limit
        } {
            self.push(PsObject::Integer(value))?;
            self.run(procedure, depth, |parser, item, depth| {
                parser.execute_nested(&item, depth)
            })?;
            // never ends in Java if it overflows
            value = value.wrapping_add(increment);
            self.budget().steps(1)?;
        }
        Ok(())
    }

    fn run(
        &mut self,
        id: ArrayId,
        depth: usize,
        execute: impl Fn(&mut Self, PsObject, usize) -> Result<()>,
    ) -> Result<()> {
        if depth >= self.budget().limits().max_depth {
            return Err(Error::Limit("nesting of PostScript procedures"));
        }
        let modifications = self.arrays.get(id.0).map(|array| array.modifications);
        let mut index = 0;
        while let Some(array) = self.arrays.get(id.0)
            && let Some(item) = array.items.get(index)
        {
            if Some(array.modifications) != modifications {
                return Err(Error::runtime("Procedure changed while it is executed"));
            }
            let item = item.clone();
            execute(self, item, depth + 1)?;
            index += 1;
        }
        Ok(())
    }
}

/// `Double.equals`
fn java_equals(first: f64, second: f64) -> bool {
    first.to_bits() == second.to_bits() || (first.is_nan() && second.is_nan())
}

/// `Math.round(double)`
fn java_round(value: f64) -> i64 {
    let floor = value.floor();
    if value - floor >= 0.5 {
        (floor + 1.0) as i64
    } else {
        floor as i64
    }
}
