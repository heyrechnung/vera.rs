// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFPDPattern.java,
// GFPDShading.java, GFPDShadingPattern.java, GFPDTilingPattern.java

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

use vera_parser::Error;
use vera_parser::cos::CosKey;

use super::color_space::optional_color_space;
use crate::model::common::{object_id, optional_link, unknown_link, unknown_property};
use crate::model::content::{ContentStream, GraphicsState, InheritedState};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use crate::pd::pattern::{PdShading, PdShadingPattern, PdTilingPattern};
use crate::pd::resources::PdResourcesHandler;
use crate::pd::structure::StructureElementAccessObject;

const TILING: &str = "PDTilingPattern";
const SHADING_PATTERN: &str = "PDShadingPattern";
const SHADING: &str = "PDShading";

pub(crate) struct TilingPattern {
    pattern: PdTilingPattern,
    handler: Rc<PdResourcesHandler>,
    inherited: Rc<RefCell<GraphicsState>>,
    stream: OnceCell<Rc<ContentStream>>,
}

impl TilingPattern {
    /// The pattern starts with the initial state of the stream it is used in.
    /// Java does not copy that state: a change made here is seen by every
    /// other tiling pattern of the stream, even by one created before.
    pub fn new(
        pattern: PdTilingPattern,
        handler: Rc<PdResourcesHandler>,
        state: Option<&GraphicsState>,
        context: &mut ValidationContext,
    ) -> ModelResult<Self> {
        let inherited = match state {
            None => Rc::new(RefCell::new(GraphicsState::new(&handler, context)?)),
            Some(state) => {
                let initial = state.initial.clone().ok_or_else(|| {
                    Error::runtime("NullPointerException: no initial graphics state")
                })?;
                for (paint, is_stroke) in [(&state.fill, false), (&state.stroke, true)] {
                    if let Some(underlying) = &paint.pattern_underlying {
                        initial.borrow_mut().paint_mut(is_stroke).color_space =
                            Some(Rc::clone(underlying));
                    }
                }
                initial
            }
        };
        if pattern.is_uncolored() {
            inherited.borrow_mut().color_operators_enabled = false;
        }
        Ok(TilingPattern {
            pattern,
            handler,
            inherited,
            stream: OnceCell::new(),
        })
    }

    pub fn key(&self) -> Option<CosKey> {
        self.pattern.object().object_key()
    }

    /// See [`ContentStream::set_repeated`].
    pub fn set_repeated(&self) {
        self.stream().set_repeated();
    }

    fn stream(&self) -> &Rc<ContentStream> {
        self.stream.get_or_init(|| {
            Rc::new(ContentStream::new(
                Some(self.pattern.contents().clone()),
                Rc::clone(&self.handler),
                InheritedState::Shared(Rc::clone(&self.inherited)),
                StructureElementAccessObject::new(self.pattern.object()),
            ))
        })
    }

    pub fn contains_transparency(&self, context: &mut ValidationContext) -> ModelResult<bool> {
        self.stream().contains_transparency(context)
    }
}

impl ModelObject<ValidationContext> for TilingPattern {
    fn object_type(&self) -> &'static str {
        TILING
    }

    fn id(&self) -> Option<String> {
        object_id(self.pattern.object(), TILING)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "nrComponents" => Ok(Some(-1).into()),
            _ => unknown_property(TILING, name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "contentStream" => {
                self.contains_transparency(context)?;
                optional_link(Some(Rc::clone(self.stream()) as Object))
            }
            _ => unknown_link(TILING, name),
        }
    }
}

struct ShadingPattern(PdShadingPattern);

pub(super) fn shading_pattern_object(pattern: PdShadingPattern) -> Object {
    Rc::new(ShadingPattern(pattern))
}

impl ModelObject<ValidationContext> for ShadingPattern {
    fn object_type(&self) -> &'static str {
        SHADING_PATTERN
    }

    fn id(&self) -> Option<String> {
        object_id(self.0.object(), SHADING_PATTERN)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "nrComponents" => Ok(Some(-1).into()),
            _ => unknown_property(SHADING_PATTERN, name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        match name {
            "shading" => optional_link(self.0.shading().map(shading_object)),
            _ => unknown_link(SHADING_PATTERN, name),
        }
    }
}

struct Shading(PdShading);

pub(crate) fn shading_object(shading: PdShading) -> Object {
    Rc::new(Shading(shading))
}

impl ModelObject<ValidationContext> for Shading {
    fn object_type(&self) -> &'static str {
        SHADING
    }

    fn id(&self) -> Option<String> {
        object_id(self.0.object(), SHADING)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        unknown_property(SHADING, name)
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "colorSpace" => {
                let color_space = self.0.color_space(&mut context.caches)?;
                optional_color_space(color_space.as_ref(), context)
            }
            _ => unknown_link(SHADING, name),
        }
    }
}
