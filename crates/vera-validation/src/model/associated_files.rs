// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model FileSpecificationKeysHelper.java

use std::collections::HashSet;

use vera_parser::cos::{CosKey, CosObject, CosType, Name};
use vera_parser::limits::{Budget, Memory};
use vera_parser::{Error, Result};

use super::ValidationContext;
use crate::pd::color::PdColorSpaceKind;
use crate::pd::ext_g_state::PdExtGState;
use crate::pd::font::PdFont;
use crate::pd::image::PdXObject;
use crate::pd::pattern::PdPattern;
use crate::pd::resources::PdResources;
use crate::pd::structure::PdStructElem;

/// Estimated bytes of a resource that still has to be searched.
const PENDING_BYTES: usize = 200;

/// Keys of the file specifications that an entry `AF` refers to.
#[derive(Debug, Default)]
pub struct AssociatedFiles {
    keys: HashSet<CosKey>,
}

impl AssociatedFiles {
    /// `af` is the value of an entry `AF`, only an array counts.
    pub fn register(&mut self, af: &CosObject) {
        let af = af.direct_base();
        let items = af.as_array().map_or(&[][..], |array| array.items());
        self.keys.extend(
            items
                .iter()
                .filter_map(|item| item.direct_base().object_key()),
        );
    }

    pub fn contains(&self, key: Option<CosKey>) -> bool {
        key.is_some_and(|key| self.keys.contains(&key))
    }

    fn register_dictionary(&mut self, dictionary: &CosObject) {
        if let Some(af) = dictionary.key("AF") {
            self.register(&af);
        }
    }
}

/// Registers the files of the whole document except those in marked content.
pub(super) fn register_associated_files(context: &mut ValidationContext) -> Result<()> {
    let document = std::rc::Rc::clone(&context.pd_document);
    let budget = std::sync::Arc::clone(context.document.budget());
    let files = &mut context.associated_files;
    files.register_dictionary(document.catalog().object());
    if let Some(root) = document.struct_tree_root() {
        register_structure_elements(files, root.struct_children(), &budget)?;
    }
    let mut search = ResourceSearch {
        context,
        visited: HashSet::new(),
        pending: Vec::new(),
        memory: Memory::new(&budget),
    };
    for page in document.pages()? {
        search.register_dictionary(page.object());
        for annotation in page.annotations() {
            search.register_dictionary(annotation.object());
            let entries = [
                annotation.normal_appearance(),
                annotation.down_appearance(),
                annotation.rollover_appearance(),
            ];
            for form in entries
                .iter()
                .flatten()
                .flat_map(|entry| entry.appearance_streams())
            {
                search.run(Resource::Form(form))?;
            }
        }
        if let Some(resources) = page.resources() {
            search.run(Resource::All(resources.clone()))?;
        }
    }
    Ok(())
}

fn register_structure_elements(
    files: &mut AssociatedFiles,
    children: Vec<PdStructElem>,
    budget: &Budget,
) -> Result<()> {
    let mut open = vec![children.into_iter()];
    while let Some(siblings) = open.last_mut() {
        let Some(element) = siblings.next() else {
            open.pop();
            continue;
        };
        budget.steps(1)?;
        files.register_dictionary(element.object());
        let children = element.struct_children();
        if !children.is_empty() {
            if open.len() >= budget.limits().max_reference_depth {
                return Err(Error::Limit("depth of the structure tree"));
            }
            open.push(children.into_iter());
        }
    }
    Ok(())
}

enum Resource {
    All(CosObject),
    Form(CosObject),
    XObject(PdResources, Name),
    ExtGState(PdResources, Name),
    Pattern(PdResources, Name),
    Font(PdResources, Name),
}

struct ResourceSearch<'c> {
    context: &'c mut ValidationContext,
    /// Indirect objects of any type.
    visited: HashSet<CosKey>,
    /// The next one is the last.
    pending: Vec<Resource>,
    memory: Memory,
}

impl ResourceSearch<'_> {
    fn register_dictionary(&mut self, dictionary: &CosObject) {
        self.context
            .associated_files
            .register_dictionary(dictionary);
    }

    fn is_new(&mut self, object: &CosObject) -> bool {
        object
            .reference_key()
            .is_none_or(|key| self.visited.insert(key))
    }

    fn run(&mut self, start: Resource) -> Result<()> {
        self.pending.push(start);
        while let Some(resource) = self.pending.pop() {
            self.memory.budget().steps(1)?;
            self.process(resource)?;
            self.memory.grow_to(self.pending.len() * PENDING_BYTES)?;
        }
        Ok(())
    }

    fn process(&mut self, resource: Resource) -> Result<()> {
        match resource {
            Resource::All(object) => {
                let resources = PdResources::new(object, &mut self.context.caches);
                self.add_all(&resources);
            }
            Resource::Form(object) => self.form(&object),
            Resource::XObject(resources, name) => {
                match resources.x_object(&name, &mut self.context.caches)? {
                    Some(PdXObject::Form(form)) => self.form(form.object()),
                    // masks and alternates of images are not searched
                    Some(other) if self.is_new(other.object()) => {
                        self.register_dictionary(other.object());
                    }
                    _ => {}
                }
            }
            Resource::ExtGState(resources, name) => {
                if let Some(state) = resources.ext_g_state(&name) {
                    self.ext_g_state(&state)?;
                }
            }
            Resource::Pattern(resources, name) => self.pattern(&resources, &name)?,
            Resource::Font(resources, name) => {
                let font = resources.font(&name, &mut self.context.fonts.caches)?;
                self.font(font);
            }
        }
        Ok(())
    }

    fn add_all(&mut self, resources: &PdResources) {
        let first = self.pending.len();
        type NamedResource = fn(PdResources, Name) -> Resource;
        let groups: [(Vec<Name>, NamedResource); 4] = [
            (resources.x_object_names(), Resource::XObject),
            (resources.ext_g_state_names(), Resource::ExtGState),
            (resources.pattern_names(), Resource::Pattern),
            (resources.font_names(), Resource::Font),
        ];
        for (names, resource) in groups {
            let names = names.into_iter();
            self.pending
                .extend(names.map(|name| resource(resources.clone(), name)));
        }
        if let Some(added) = self.pending.get_mut(first..) {
            added.reverse();
        }
    }

    fn own_resources(&mut self, object: &CosObject) {
        let resources = object.key("Resources").unwrap_or_default();
        if resources.cos_type() == CosType::Dictionary {
            self.pending.push(Resource::All(resources));
        }
    }

    fn form(&mut self, form: &CosObject) {
        if self.is_new(form) {
            self.register_dictionary(form);
            self.own_resources(form);
        }
    }

    fn pattern(&mut self, resources: &PdResources, name: &Name) -> Result<()> {
        let Some(color_space) = resources.pattern(name, &mut self.context.caches)? else {
            return Ok(());
        };
        let PdColorSpaceKind::Pattern(pattern) = color_space.kind() else {
            return Ok(());
        };
        if !self.is_new(&pattern.object()) {
            return Ok(());
        }
        match pattern {
            PdPattern::Tiling(pattern) => self.own_resources(pattern.object()),
            PdPattern::Shading(pattern) => {
                if let Some(state) = pattern.ext_g_state() {
                    self.ext_g_state(&state)?;
                }
            }
            PdPattern::Unspecified { .. } => {}
        }
        Ok(())
    }

    fn ext_g_state(&mut self, state: &PdExtGState) -> Result<()> {
        if self.is_new(state.object()) {
            let font = state.font(&mut self.context.fonts.caches)?;
            self.font(font);
        }
        Ok(())
    }

    fn font(&mut self, font: Option<PdFont>) {
        let Some(font) = font else {
            return;
        };
        if self.is_new(font.dictionary())
            && let Some(type3) = font.as_type3()
        {
            self.pending.push(Resource::All(type3.resources()));
        }
    }
}
