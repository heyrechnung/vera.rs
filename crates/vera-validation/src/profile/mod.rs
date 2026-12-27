// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/pdfa/validation/profiles/{ValidationProfileImpl,RuleImpl,RuleIdImpl,VariableImpl}.java
//! The validation profiles, compiled in from `profiles/*.xml`.
//!
//! The profiles are © veraPDF Consortium, licensed under CC BY 4.0, see
//! `profiles/NOTICE.txt`.

use std::fmt;

use crate::Flavour;
use crate::Specification;
use crate::expression::{Test, ValueExpression};

#[derive(Debug)]
pub struct Profile {
    pub flavour: Flavour,
    pub name: &'static str,
    pub description: &'static str,
    pub creator: &'static str,
    /// Time stamp of the original profile, `2017-08-25T07:59:15.826Z`.
    pub created: &'static str,
    pub rules: &'static [Rule],
    pub variables: &'static [Variable],
}

#[derive(Debug)]
pub struct Rule {
    pub id: RuleId,
    /// Model type the rule applies to, with all its sub types.
    pub object: &'static str,
    /// Checked after all objects have been visited.
    pub deferred: bool,
    pub description: &'static str,
    pub test: &'static Test,
    /// Error message with the placeholders `%1`, `%2`, ...
    pub message: &'static str,
    pub arguments: &'static [&'static ValueExpression],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RuleId {
    pub specification: Specification,
    pub clause: &'static str,
    pub test_number: u32,
}

/// A value that rules can use, taken from the last visited object of a type.
/// All variables start as null.
#[derive(Debug)]
pub struct Variable {
    pub name: &'static str,
    pub object: &'static str,
    pub value: &'static ValueExpression,
}

impl Profile {
    pub fn for_flavour(flavour: Flavour) -> &'static Profile {
        match flavour {
            Flavour::Pdfa1A => &generated::PDFA_1_A,
            Flavour::Pdfa1B => &generated::PDFA_1_B,
            Flavour::Pdfa2A => &generated::PDFA_2_A,
            Flavour::Pdfa2B => &generated::PDFA_2_B,
            Flavour::Pdfa2U => &generated::PDFA_2_U,
            Flavour::Pdfa3A => &generated::PDFA_3_A,
            Flavour::Pdfa3B => &generated::PDFA_3_B,
            Flavour::Pdfa3U => &generated::PDFA_3_U,
            Flavour::Pdfa4 => &generated::PDFA_4,
            Flavour::Pdfa4E => &generated::PDFA_4_E,
            Flavour::Pdfa4F => &generated::PDFA_4_F,
        }
    }
}

/// `ISO_19005_3 6.2.4.3-2`
impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let specification = self.specification.report_id();
        write!(f, "{specification} {}-{}", self.clause, self.test_number)
    }
}

mod generated {
    use super::{Profile, Rule, RuleId, Variable};
    use crate::expression::{
        Arithmetic, Comparison, Condition, Filter, Pattern, Term, Test, ValueExpression,
    };
    use crate::{Flavour, Specification};

    include!(concat!(env!("OUT_DIR"), "/profiles.rs"));
}
