// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/pdfa/validation/validators/{BaseValidator,FastFailValidator,FlavourValidator,ValidatorConfigImpl}.java
//! Applies the rules of a profile to an object model.

mod location;
mod result;

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use vera_parser::limits::{Budget, Memory};
use vera_parser::{Error, Result};

use crate::expression::{Variables, argument_text};
use crate::model::{LinkedObjects, ModelError, ModelRef, ModelType, Value};
use crate::profile::{Profile, Rule};
use location::{Location, remove_hash_codes};
pub use result::{Check, NotCheckedReason, RuleSummary, ValidationResult, ValidationStatus};

/// `BaseValidator.MAX_CHECKS_NUMBER`
const MAX_LISTED_CHECKS: usize = 10_000;

const RECENT_PLANS: usize = 64;

const VISIT_STEPS: u64 = 3;
/// Estimated bytes of an object on the stack.
const VISIT_BYTES: usize = 300;
/// Estimated bytes of an ID besides its text.
const ID_BYTES: usize = 80;
const DEFERRED_BYTES: usize = 40;
const CHECK_BYTES: usize = 200;

#[derive(Debug, Clone)]
pub struct ValidatorConfig {
    /// Ends the run after this many failed checks. `None` finds them all.
    pub max_failures: Option<u64>,
    /// Failed checks listed for each rule. `None` lists them all.
    pub max_listed_failures: Option<u64>,
    /// Lists passed checks as well.
    pub list_passed_checks: bool,
    pub show_error_messages: bool,
}

impl Default for ValidatorConfig {
    fn default() -> Self {
        ValidatorConfig {
            max_failures: None,
            max_listed_failures: Some(100),
            list_passed_checks: false,
            show_error_messages: true,
        }
    }
}

/// Visits every object that is reachable from `root` and checks it.
///
/// An error means that there is no result, also not a partial one; see
/// [`ValidationResult::failed`].
pub fn validate<C>(
    profile: &'static Profile,
    root: ModelRef<C>,
    context: &mut C,
    config: &ValidatorConfig,
    budget: &Arc<Budget>,
) -> Result<ValidationResult> {
    let mut run = Run {
        profile,
        config,
        context,
        plans: std::iter::repeat_with(|| None)
            .take(ModelType::all().len())
            .collect(),
        recent_plans: [const { None }; RECENT_PLANS],
        variables: Variables::default(),
        stack: Vec::new(),
        known_ids: KnownIds::new(budget),
        local_ids: Vec::new(),
        deferred: std::iter::repeat_with(Vec::new)
            .take(profile.rules.len())
            .collect(),
        memory: Memory::new(budget),
        location_memory: Memory::new(budget),
        live_locations: Rc::default(),
        failures: 0,
        aborted: false,
        unsupported: None,
        result: ValidationResult {
            profile,
            status: ValidationStatus::Compliant,
            total_checks: 0,
            rules: RuleSummary::for_profile(profile),
            checks: Vec::new(),
            visited_objects: 0,
        },
    };
    run.visit_all(root)?;
    run.check_deferred()?;
    Ok(run.finish())
}

/// What applies to the objects of one model type.
struct TypePlan {
    model_type: &'static ModelType,
    /// Indexes into the rules of the profile, own type first.
    rules: Vec<usize>,
    /// Indexes into the variables of the profile.
    variables: Vec<usize>,
}

struct Visit<C> {
    object: ModelRef<C>,
    location: Rc<Location>,
}

/// IDs of objects that were ever put on the stack.
struct KnownIds {
    ids: HashSet<Rc<str>>,
    memory: Memory,
}

impl KnownIds {
    fn new(budget: &Arc<Budget>) -> Self {
        KnownIds {
            ids: HashSet::new(),
            memory: Memory::new(budget),
        }
    }

    /// False if the ID is already known.
    fn insert(&mut self, id: &Rc<str>) -> Result<bool> {
        let is_new = self.ids.insert(Rc::clone(id));
        if is_new {
            self.memory.add(ID_BYTES + id.len())?;
        }
        Ok(is_new)
    }
}

/// What the validation still has to visit.
enum Pending<C> {
    Object(Visit<C>),
    Sequence {
        parent: Rc<Location>,
        link: &'static str,
        next_index: usize,
        objects: Box<dyn ExactSizeIterator<Item = ModelRef<C>>>,
    },
}

struct Run<'a, C> {
    profile: &'static Profile,
    config: &'a ValidatorConfig,
    context: &'a mut C,
    /// By index of the model type, filled when the type is first seen.
    plans: Vec<Option<Rc<TypePlan>>>,
    /// The plans found last, by the address of the type name. Comparing names
    /// would take a large part of the time.
    recent_plans: [Option<(&'static str, Rc<TypePlan>)>; RECENT_PLANS],
    variables: Variables,
    stack: Vec<Pending<C>>,
    known_ids: KnownIds,
    /// Local IDs for each sequence on the stack.
    local_ids: Vec<KnownIds>,
    /// Objects for each deferred rule.
    deferred: Vec<Vec<Visit<C>>>,
    /// For the deferred and the listed checks.
    memory: Memory,
    location_memory: Memory,
    /// Locations that an object on the stack or its path still needs.
    live_locations: Rc<Cell<usize>>,
    failures: u64,
    aborted: bool,
    unsupported: Option<&'static str>,
    result: ValidationResult,
}

impl<C> Run<'_, C> {
    fn visit_all(&mut self, root: ModelRef<C>) -> Result<()> {
        let location = Location::root(&self.live_locations);
        if let Some(id) = root.id() {
            self.known_ids.insert(&id.into())?;
        }
        self.push(Visit {
            object: root,
            location,
        })?;
        while !self.aborted {
            let Some(visit) = self.next_visit()? else {
                break;
            };
            self.result.visited_objects += 1;
            self.visit(&visit)?;
        }
        Ok(())
    }

    fn next_visit(&mut self) -> Result<Option<Visit<C>>> {
        loop {
            match self.stack.last_mut() {
                Some(Pending::Sequence {
                    parent,
                    link,
                    next_index,
                    objects,
                }) if objects.len() > 0 => {
                    let object = objects
                        .next()
                        .ok_or_else(|| Error::runtime("a list of objects ended too early"))?;
                    let location = Location::child(parent, link, *next_index, None, None);
                    *next_index += 1;
                    self.count_visit()?;
                    return Ok(Some(Visit { object, location }));
                }
                _ => {}
            }
            match self.stack.pop() {
                Some(Pending::Object(visit)) => return Ok(Some(visit)),
                Some(Pending::Sequence { .. }) => {
                    self.local_ids.pop();
                }
                None => return Ok(None),
            }
        }
    }

    /// Rules see the variables as they were before this object.
    fn visit(&mut self, visit: &Visit<C>) -> Result<()> {
        let plan = self.plan(visit.object.object_type())?;
        for &index in &plan.rules {
            let rule = &self.profile.rules[index];
            if rule.deferred {
                self.memory.add(DEFERRED_BYTES)?;
                self.deferred[index].push(Visit {
                    object: Rc::clone(&visit.object),
                    location: Rc::clone(&visit.location),
                });
            } else {
                self.check(index, visit)?;
            }
        }
        for &index in &plan.variables {
            self.update_variable(index, visit)?;
        }
        self.push_linked_objects(plan.model_type, visit)
    }

    fn plan(&mut self, object_type: &'static str) -> Result<Rc<TypePlan>> {
        let slot = object_type.as_ptr().addr() / size_of::<usize>() % RECENT_PLANS;
        if let Some((name, plan)) = &self.recent_plans[slot]
            && std::ptr::eq(*name, object_type)
        {
            return Ok(Rc::clone(plan));
        }
        let plan = self.find_plan(object_type)?;
        self.recent_plans[slot] = Some((object_type, Rc::clone(&plan)));
        Ok(plan)
    }

    fn find_plan(&mut self, object_type: &str) -> Result<Rc<TypePlan>> {
        let index = ModelType::index_of(object_type)
            .ok_or_else(|| Error::runtime(format!("unknown model type {object_type}")))?;
        if let Some(plan) = &self.plans[index] {
            return Ok(Rc::clone(plan));
        }
        let model_type = &ModelType::all()[index];
        let mut plan = TypePlan {
            model_type,
            rules: Vec::new(),
            variables: Vec::new(),
        };
        for name in std::iter::once(&model_type.name).chain(model_type.super_types) {
            let rules = self.profile.rules.iter().enumerate();
            plan.rules
                .extend(rules.filter(|(_, r)| r.object == *name).map(|(i, _)| i));
            let variables = self.profile.variables.iter().enumerate();
            plan.variables
                .extend(variables.filter(|(_, v)| v.object == *name).map(|(i, _)| i));
        }
        let plan = Rc::new(plan);
        self.plans[index] = Some(Rc::clone(&plan));
        Ok(plan)
    }

    fn update_variable(&mut self, index: usize, visit: &Visit<C>) -> Result<()> {
        let variable = &self.profile.variables[index];
        let value = variable
            .value
            .evaluate(&*visit.object, self.context, &self.variables);
        let value = match value {
            Ok(value) => Ok(value),
            Err(ModelError::Unsupported(reason)) => Err(reason),
            Err(ModelError::Failed(error)) => return Err(error),
        };
        self.variables.set(variable.name, value);
        Ok(())
    }

    /// The links are read from last to first, so that the stack returns the
    /// objects in the order of the model. An object that two links lead to
    /// belongs to the later link.
    fn push_linked_objects(&mut self, model_type: &ModelType, visit: &Visit<C>) -> Result<()> {
        for &link in model_type.links.iter().rev() {
            let objects = match visit.object.link(link, self.context) {
                Ok(LinkedObjects::Objects(objects)) => objects,
                Ok(LinkedObjects::Sequence(objects)) => {
                    self.memory.budget().steps(objects.len() as u64)?;
                    self.local_ids.push(KnownIds::new(self.memory.budget()));
                    self.stack.push(Pending::Sequence {
                        parent: Rc::clone(&visit.location),
                        link,
                        next_index: 0,
                        objects,
                    });
                    continue;
                }
                Err(ModelError::Unsupported(reason)) => {
                    self.unsupported.get_or_insert(reason);
                    continue;
                }
                Err(ModelError::Failed(error)) => return Err(error),
            };
            self.memory.budget().steps(objects.len() as u64)?;
            for (index, object) in objects.into_iter().enumerate().rev() {
                let Some(object) = object else {
                    return Err(Error::runtime(format!(
                        "There is a null link in an object. Context of the link: {}/{link}[{index}]",
                        visit.location.path()
                    )));
                };
                let id: Option<Rc<str>> = object.id().map(Rc::from);
                if let Some(id) = &id {
                    let local_ids = self.local_ids.last_mut();
                    let known_ids = local_ids
                        .filter(|_| object.has_local_id())
                        .unwrap_or(&mut self.known_ids);
                    if !known_ids.insert(id)? {
                        continue;
                    }
                }
                let extra = object.extra_context();
                let location = Location::child(&visit.location, link, index, id, extra);
                self.push(Visit { object, location })?;
            }
        }
        Ok(())
    }

    fn push(&mut self, visit: Visit<C>) -> Result<()> {
        self.count_visit()?;
        self.stack.push(Pending::Object(visit));
        Ok(())
    }

    fn count_visit(&self) -> Result<()> {
        self.memory.budget().steps(VISIT_STEPS)?;
        let live = self.live_locations.get();
        self.location_memory.grow_to(live * VISIT_BYTES)
    }

    /// The original checks deferred rules in hash order, this port in the
    /// order of the profile.
    fn check_deferred(&mut self) -> Result<()> {
        for index in 0..self.deferred.len() {
            for visit in std::mem::take(&mut self.deferred[index]) {
                if self.aborted {
                    return Ok(());
                }
                self.check(index, &visit)?;
            }
        }
        Ok(())
    }

    /// An aborted run still evaluates the other rules of the current object,
    /// which can fail, but no longer counts them.
    fn check(&mut self, index: usize, visit: &Visit<C>) -> Result<()> {
        let rule = &self.profile.rules[index];
        let passed = rule
            .test
            .evaluate(&*visit.object, self.context, &self.variables);
        let passed = match passed {
            Ok(passed) => passed,
            Err(ModelError::Unsupported(reason)) => {
                self.result.rules[index].unsupported += 1;
                self.unsupported.get_or_insert(reason);
                return Ok(());
            }
            Err(ModelError::Failed(error)) => return Err(error),
        };
        if self.aborted {
            return Ok(());
        }
        self.result.total_checks += 1;
        let listed = self.result.checks.len();
        if passed {
            self.result.rules[index].passed += 1;
            if self.config.list_passed_checks && listed <= MAX_LISTED_CHECKS {
                self.list(rule, visit, true)?;
            }
            return Ok(());
        }
        self.result.rules[index].failed += 1;
        let failures_of_rule = self.result.rules[index].failed;
        let wanted = self
            .config
            .max_listed_failures
            .is_none_or(|max| failures_of_rule <= max);
        if wanted && (listed <= MAX_LISTED_CHECKS || failures_of_rule <= 1) {
            self.list(rule, visit, false)?;
        }
        self.failures += 1;
        if self
            .config
            .max_failures
            .is_some_and(|max| self.failures >= max)
        {
            self.aborted = true;
        }
        Ok(())
    }

    fn list(&mut self, rule: &'static Rule, visit: &Visit<C>, passed: bool) -> Result<()> {
        self.use_text(CHECK_BYTES + visit.location.path_length())?;
        let mut message = None;
        let mut arguments = Vec::new();
        if !passed && self.config.show_error_messages {
            let mut supported = true;
            for argument in rule.arguments {
                let value = argument.evaluate(&*visit.object, self.context, &self.variables);
                let text = match value {
                    Ok(value) => self.argument_text(&value)?,
                    Err(ModelError::Unsupported(_)) => {
                        supported = false;
                        None
                    }
                    Err(ModelError::Failed(error)) => return Err(error),
                };
                arguments.push(text);
            }
            if supported {
                message = Some(self.message(rule.message, &arguments)?);
            }
        }
        self.result.checks.push(Check {
            ordinal: self.result.total_checks,
            rule,
            passed,
            object_type: visit.object.object_type(),
            context: remove_hash_codes(&visit.location.path()),
            object_context: visit.object.context(),
            message,
            arguments,
        });
        Ok(())
    }

    fn argument_text(&mut self, value: &Value) -> Result<Option<String>> {
        if let Value::String(text) = value {
            self.use_text(text.len())?;
        }
        Ok(argument_text(value))
    }

    /// `BaseValidator.createErrorMessage`: the arguments are inserted one after
    /// the other from the last to the first, so a placeholder inside a value is
    /// replaced too. `%null%` stands for the name that no argument has.
    fn message(&mut self, template: &str, arguments: &[Option<String>]) -> Result<String> {
        let mut message = template.to_owned();
        for (index, argument) in arguments.iter().enumerate().rev() {
            let value = argument.as_deref().unwrap_or("null");
            for placeholder in ["%null%", &format!("%{}", index + 1)] {
                let count = message.matches(placeholder).count();
                self.use_text(count.saturating_mul(value.len()))?;
                if count > 0 {
                    message = message.replace(placeholder, value);
                }
            }
        }
        Ok(message)
    }

    fn use_text(&mut self, bytes: usize) -> Result<()> {
        self.memory.add(bytes.saturating_mul(2))
    }

    fn finish(self) -> ValidationResult {
        let mut result = self.result;
        result.status = if self.failures > 0 {
            ValidationStatus::NotCompliant
        } else if let Some(reason) = self.unsupported {
            ValidationStatus::NotChecked(NotCheckedReason::Unsupported(reason))
        } else {
            ValidationStatus::Compliant
        };
        result
    }
}
