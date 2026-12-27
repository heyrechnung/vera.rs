// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/pdfa/results/{ValidationResultImpl,TestAssertionImpl,LocationImpl}.java

use vera_parser::Error;

use crate::profile::{Profile, Rule};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationStatus {
    Compliant,
    NotCompliant,
    NotChecked(NotCheckedReason),
}

/// Why the document could not be checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotCheckedReason {
    /// The original ends without a result too, or a limit was reached.
    Failed(Error),
    /// This port cannot evaluate something that the profile asks for.
    Unsupported(&'static str),
}

#[derive(Debug, Clone)]
pub struct ValidationResult {
    pub profile: &'static Profile,
    pub status: ValidationStatus,
    /// `getTotalAssertions()`: evaluated rules, unsupported ones excluded.
    pub total_checks: u64,
    /// One entry for each rule of the profile, in the order of the profile.
    pub rules: Vec<RuleSummary>,
    /// Failed checks in the order in which they were found, and passed ones if
    /// the configuration asks for them.
    pub checks: Vec<Check>,
    /// Objects that were visited, for a budget over several runs.
    pub visited_objects: u64,
}

/// A rule that applied to no object has only zeros.
#[derive(Debug, Clone)]
pub struct RuleSummary {
    pub rule: &'static Rule,
    pub passed: u64,
    pub failed: u64,
    /// Checks that this port could not evaluate.
    pub unsupported: u64,
}

/// `TestAssertion`
#[derive(Debug, Clone)]
pub struct Check {
    /// Position among all checks of the run, starting at 1.
    pub ordinal: u64,
    pub rule: &'static Rule,
    pub passed: bool,
    /// Type of the checked object, a sub type of `rule.object` or that itself.
    pub object_type: &'static str,
    /// Path to the object: `root/document[0]/pages[0](8 0 obj PDPage)`
    pub context: String,
    /// `getContext()` of the object.
    pub object_context: Option<String>,
    /// Only for failed checks, and only if messages are asked for and all
    /// arguments are supported.
    pub message: Option<String>,
    /// Values of the error arguments; `None` is null.
    pub arguments: Vec<Option<String>>,
}

impl ValidationResult {
    /// The result for a document whose validation ended with an error.
    pub fn failed(profile: &'static Profile, error: Error) -> Self {
        ValidationResult {
            profile,
            status: ValidationStatus::NotChecked(NotCheckedReason::Failed(error)),
            total_checks: 0,
            rules: RuleSummary::for_profile(profile),
            checks: Vec::new(),
            visited_objects: 0,
        }
    }

    pub fn is_compliant(&self) -> bool {
        self.status == ValidationStatus::Compliant
    }

    pub fn failed_checks(&self) -> impl Iterator<Item = &Check> {
        self.checks.iter().filter(|check| !check.passed)
    }
}

impl RuleSummary {
    pub(super) fn for_profile(profile: &'static Profile) -> Vec<RuleSummary> {
        let summary = |rule| RuleSummary {
            rule,
            passed: 0,
            failed: 0,
            unsupported: 0,
        };
        profile.rules.iter().map(summary).collect()
    }
}
