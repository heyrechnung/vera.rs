// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>

use std::collections::VecDeque;
use std::rc::Rc;

use vera_parser::Result;
use vera_parser::cos::CosObject;
use vera_parser::limits::Memory;
use vera_parser::parser::{ContentTokens, TokenPosition};

use super::operator::{Details, Operator};
use super::operator_type::{Action, operator_type};
use crate::model::Object;

const RECENT_DETAILS: usize = 8;

/// The operators of a content stream. The objects of the model are created
/// when [`Operators`] reaches them.
pub(super) struct OperatorList {
    tokens: ContentTokens,
    details: Vec<DetailsEntry>,
    len: usize,
}

/// The details of an operator and of the following ones of its type, up to the
/// next entry for this type.
struct DetailsEntry {
    /// Number of the operator in the stream.
    operator: usize,
    /// `None` if the operator is not part of the model.
    details: Option<Rc<Details>>,
}

/// The details that apply to each operator type.
#[derive(Default)]
struct CurrentDetails(Vec<(&'static str, Option<Rc<Details>>)>);

impl CurrentDetails {
    fn get(&self, object_type: &'static str) -> Option<&Option<Rc<Details>>> {
        let mut entries = self.0.iter();
        let entry = entries.find(|(known, _)| *known == object_type)?;
        Some(&entry.1)
    }

    fn set(&mut self, object_type: &'static str, details: Option<Rc<Details>>) {
        match self.0.iter_mut().find(|(known, _)| *known == object_type) {
            Some(entry) => entry.1 = details,
            None => self.0.push((object_type, details)),
        }
    }
}

/// Collects the details while the operators are read in order.
#[derive(Default)]
pub(super) struct OperatorListBuilder {
    entries: Vec<DetailsEntry>,
    current: CurrentDetails,
    /// For operators that switch between a few colors or fonts.
    recent: VecDeque<Rc<Details>>,
    len: usize,
}

impl OperatorListBuilder {
    /// Adds an operator that has no details.
    pub fn list(&mut self) {
        self.len += 1;
    }

    /// `None` leaves the operator out of the model.
    pub fn list_with_details(
        &mut self,
        operator: usize,
        object_type: &'static str,
        details: Option<Details>,
        memory: &Memory,
    ) -> Result<()> {
        if details.is_some() {
            self.len += if object_type == "Op_EI" { 3 } else { 1 };
        }
        if let Some(current) = self.current.get(object_type) {
            match (current, &details) {
                (None, None) => return Ok(()),
                (Some(current), Some(details)) if current.is_same(details) => return Ok(()),
                _ => {}
            }
        }
        memory.add(2 * size_of::<DetailsEntry>())?;
        let details = match details {
            Some(details) => Some(self.shared(details, memory)?),
            None => None,
        };
        self.current.set(object_type, details.clone());
        self.entries.push(DetailsEntry { operator, details });
        Ok(())
    }

    fn shared(&mut self, details: Details, memory: &Memory) -> Result<Rc<Details>> {
        if let Some(known) = self.recent.iter().find(|known| known.is_same(&details)) {
            return Ok(Rc::clone(known));
        }
        memory.add(details.estimated_bytes())?;
        let details = Rc::new(details);
        if self.recent.len() == RECENT_DETAILS {
            self.recent.pop_front();
        }
        self.recent.push_back(Rc::clone(&details));
        Ok(details)
    }

    pub fn finish(self, tokens: ContentTokens) -> OperatorList {
        OperatorList {
            tokens,
            details: self.entries,
            len: self.len,
        }
    }
}

/// The objects for the operators of a list, in order.
pub(super) struct Operators {
    list: Rc<OperatorList>,
    remaining: usize,
    position: TokenPosition,
    /// Number of the next operator in the stream.
    operator: usize,
    next_entry: usize,
    current: CurrentDetails,
    /// Shared by the operators without details.
    no_details: Rc<Details>,
    saved_states: i64,
    /// `EI` and `ID` of the inline image that was reached.
    inline_image: Vec<Object>,
}

impl Operators {
    pub fn new(list: Rc<OperatorList>) -> Self {
        Operators {
            remaining: list.len,
            list,
            position: TokenPosition::default(),
            operator: 0,
            next_entry: 0,
            current: CurrentDetails::default(),
            no_details: Rc::new(Details::None),
            saved_states: 0,
            inline_image: Vec::new(),
        }
    }

    /// The details of the operator that was just read.
    fn recorded_details(&mut self, object_type: &'static str) -> Option<Rc<Details>> {
        if let Some(entry) = self.list.details.get(self.next_entry)
            && entry.operator + 1 == self.operator
        {
            self.current.set(object_type, entry.details.clone());
            self.next_entry += 1;
        }
        self.current.get(object_type).cloned().flatten()
    }

    fn read(&mut self) -> Option<Object> {
        let list = Rc::clone(&self.list);
        loop {
            let instruction = list.tokens.next_instruction(&mut self.position)?;
            self.operator += 1;
            let Some((object_type, action)) = operator_type(instruction.operator) else {
                let details = Rc::new(Details::Unknown(instruction.operator.into()));
                let operands = list.tokens.operands(&instruction);
                return Some(operator("Op_Undefined", operands, details));
            };
            let recorded = match action {
                Action::List => Some(Rc::clone(&self.no_details)),
                _ => self.recorded_details(object_type),
            };
            let Some(mut details) = recorded else {
                continue;
            };
            match action {
                Action::SaveState => {
                    self.saved_states += 1;
                    details = Rc::new(Details::NestingLevel(self.saved_states));
                }
                Action::RestoreState => self.saved_states = (self.saved_states - 1).max(0),
                _ => {}
            }
            let operands = list.tokens.operands(&instruction);
            if matches!(action, Action::InlineImage) {
                let image_data = operator("Op_ID", operands.clone(), Rc::clone(&self.no_details));
                self.inline_image = vec![operator(object_type, operands, details), image_data];
                return Some(operator("Op_BI", Vec::new(), Rc::clone(&self.no_details)));
            }
            return Some(operator(object_type, operands, details));
        }
    }
}

fn operator(object_type: &'static str, operands: Vec<CosObject>, details: Rc<Details>) -> Object {
    Rc::new(Operator {
        object_type,
        operands,
        details,
    })
}

impl Iterator for Operators {
    type Item = Object;

    fn next(&mut self) -> Option<Object> {
        let next = self.inline_image.pop().or_else(|| self.read())?;
        self.remaining = self.remaining.saturating_sub(1);
        Some(next)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl ExactSizeIterator for Operators {}
