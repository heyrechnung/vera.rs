// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-model v1.30.4: the generated GenericModelObject

use std::rc::Rc;

use vera_parser::Error;

pub type ModelRef<C> = Rc<dyn ModelObject<C>>;

pub type ModelResult<T> = Result<T, ModelError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    /// Ends the validation without a result.
    Failed(Error),
    /// This port does not compute the value, the reason says why. The run goes
    /// on, but its result can no longer be "compliant".
    Unsupported(&'static str),
}

impl From<Error> for ModelError {
    fn from(error: Error) -> Self {
        ModelError::Failed(error)
    }
}

/// Value of a model property as a rule expression sees it.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Boolean(bool),
    Integer(i64),
    Real(f64),
    String(Rc<str>),
}

/// The objects of a link.
pub enum LinkedObjects<C> {
    /// A `None` entry is Java's null in a link list, which ends the validation.
    Objects(Vec<Option<ModelRef<C>>>),
    /// Objects that are created when the validation reaches them. They have
    /// neither an ID nor an extra context.
    Sequence(Box<dyn ExactSizeIterator<Item = ModelRef<C>>>),
}

/// An object that rules apply to. `C` is the state of one validation run; a
/// getter may read and change it, so the order of calls matters.
///
/// Objects belong to a single run and stay on its thread.
pub trait ModelObject<C> {
    /// `getObjectType()`; super types and link order follow from it, see
    /// [`ModelType`](super::ModelType).
    fn object_type(&self) -> &'static str;

    /// `getID()`: objects with the same ID are checked once.
    fn id(&self) -> Option<String> {
        None
    }

    /// True if only objects under the same [`LinkedObjects::Sequence`] can have
    /// this ID, so that it does not have to be kept after the sequence.
    fn has_local_id(&self) -> bool {
        false
    }

    /// `getExtraContext()`
    fn extra_context(&self) -> Option<String> {
        None
    }

    /// `getContext()`
    fn context(&self) -> Option<String> {
        None
    }

    fn property(&self, name: &str, context: &mut C) -> ModelResult<Value>;

    /// `getLinkedObjects(link)`. A `None` entry is Java's null in a link list,
    /// which ends the validation.
    fn linked_objects(&self, link: &str, context: &mut C) -> ModelResult<Vec<Option<ModelRef<C>>>>;

    /// Like [`linked_objects`](Self::linked_objects), but without creating
    /// every object of a long list at once.
    fn link(&self, link: &str, context: &mut C) -> ModelResult<LinkedObjects<C>> {
        self.linked_objects(link, context)
            .map(LinkedObjects::Objects)
    }
}
