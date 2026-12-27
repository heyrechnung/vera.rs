// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>

use std::collections::HashMap;
use std::fmt::Write;

use roxmltree::{Document, Node};

use crate::expression;
use crate::model::ModelTypes;

#[derive(Default)]
pub struct ProfileWriter {
    out: String,
    /// Reference to each shared static, by the Rust source of its value.
    statics: HashMap<String, String>,
}

impl ProfileWriter {
    pub fn add(&mut self, source: &str, types: &mut ModelTypes) {
        let document = Document::parse(source).expect("profile XML");
        let root = document.root_element();
        let flavour = attribute(root, "flavour");
        let details = child(root, "details");

        let variables: Vec<Node> = elements(child(root, "variables"), "variable").collect();
        let variable_names: Vec<&str> = variables.iter().map(|v| attribute(*v, "name")).collect();

        let mut rules = String::new();
        for rule in elements(child(root, "rules"), "rule") {
            self.rule(rule, &variable_names, types, &mut rules);
        }

        let mut variable_list = String::new();
        for variable in &variables {
            assert_eq!(
                text(child(*variable, "defaultValue")),
                "null",
                "default value of a variable"
            );
            let object = attribute(*variable, "object");
            let value = self.term(
                object,
                text(child(*variable, "value")),
                &variable_names,
                types,
            );
            writeln!(
                variable_list,
                "Variable {{ name: {:?}, object: {object:?}, value: {value} }},",
                attribute(*variable, "name")
            )
            .expect("write to string");
        }

        writeln!(
            self.out,
            "pub(super) static {flavour}: Profile = Profile {{ flavour: Flavour::{flavour_variant}, name: {:?}, \
             description: {:?}, creator: {:?}, created: {:?}, rules: &[\n{rules}], variables: &[\n{variable_list}] }};",
            text(child(details, "name")),
            text(child(details, "description")),
            attribute(details, "creator"),
            attribute(details, "created"),
            flavour_variant = flavour_variant(flavour),
        )
        .expect("write to string");
    }

    pub fn finish(self) -> String {
        self.out
    }

    fn rule(&mut self, rule: Node, variables: &[&str], types: &mut ModelTypes, out: &mut String) {
        let object = attribute(rule, "object");
        let id = child(rule, "id");
        let specification = attribute(id, "specification")
            .strip_prefix("ISO_19005_")
            .unwrap_or_else(|| panic!("specification of a rule"));
        let error = child(rule, "error");

        let test = expression::condition(
            object,
            &collapse_white_space(text(child(rule, "test"))),
            variables,
            types,
        );
        let test = self.shared("Test", &test);
        let arguments: Vec<String> = elements(child(error, "arguments"), "argument")
            .map(|argument| {
                assert!(argument.attribute("name").is_none(), "named error argument");
                self.term(object, text(argument), variables, types)
            })
            .collect();

        writeln!(
            out,
            "Rule {{ id: RuleId {{ specification: Specification::Iso19005_{specification}, clause: {:?}, test_number: {} }}, \
             object: {object:?}, deferred: {}, description: {:?}, test: {test}, message: {:?}, arguments: &[{}] }},",
            attribute(id, "clause"),
            attribute(id, "testNumber"),
            rule.attribute("deferred") == Some("true"),
            collapse_white_space(text(child(rule, "description"))),
            text(child(error, "message")),
            arguments.join(", "),
        )
        .expect("write to string");
    }

    fn term(
        &mut self,
        object: &str,
        source: &str,
        variables: &[&str],
        types: &mut ModelTypes,
    ) -> String {
        let value = expression::term(object, source, variables, types);
        self.shared("ValueExpression", &value)
    }

    /// Defines equal expressions of different profiles once.
    fn shared(&mut self, rust_type: &str, value: &str) -> String {
        if let Some(reference) = self.statics.get(value) {
            return reference.clone();
        }
        let name = format!("EXPRESSION_{}", self.statics.len());
        writeln!(self.out, "static {name}: {rust_type} = {value};").expect("write to string");
        let reference = format!("&{name}");
        self.statics.insert(value.to_owned(), reference.clone());
        reference
    }
}

/// `PDFA_3_B` becomes `Pdfa3B`.
fn flavour_variant(id: &str) -> String {
    let rest = id.strip_prefix("PDFA_").expect("PDF/A flavour");
    format!("Pdfa{}", rest.replace('_', ""))
}

/// `RuleImpl.getStringWithoutProfilesTabulation`
fn collapse_white_space(text: &str) -> String {
    let is_space = |c: char| matches!(c, ' ' | '\t'..='\r' | '\u{A0}' | '\u{2007}' | '\u{202F}');
    let mut result = String::new();
    let mut in_space = false;
    for c in text.chars() {
        if !is_space(c) {
            result.push(c);
        } else if !in_space {
            result.push(' ');
        }
        in_space = is_space(c);
    }
    result
}

fn elements<'a, 'i>(
    parent: Node<'a, 'i>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    parent
        .children()
        .filter(move |node| node.tag_name().name() == name)
}

fn child<'a, 'i>(parent: Node<'a, 'i>, name: &'static str) -> Node<'a, 'i> {
    elements(parent, name)
        .next()
        .unwrap_or_else(|| panic!("missing element {name}"))
}

fn attribute<'a>(node: Node<'a, '_>, name: &str) -> &'a str {
    node.attribute(name)
        .unwrap_or_else(|| panic!("missing attribute {name}"))
}

fn text<'a>(node: Node<'a, '_>) -> &'a str {
    node.text().unwrap_or("")
}
