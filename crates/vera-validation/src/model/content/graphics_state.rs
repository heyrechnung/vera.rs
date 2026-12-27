// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GraphicState.java,
// RenderingMode.java

use std::cell::RefCell;
use std::rc::Rc;

use vera_parser::Result;
use vera_parser::cos::{CosObject, CosType};

use crate::model::ValidationContext;
use crate::model::color::PaintOptions;
use crate::pd::color::PdColorSpace;
use crate::pd::ext_g_state::PdExtGState;
use crate::pd::font::PdFont;
use crate::pd::resources::PdResourcesHandler;

/// `Tr` of the text state, 0 to 7.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RenderingMode(i32);

impl RenderingMode {
    pub const FILL: Self = RenderingMode(0);

    /// The mode that `Tr` sets. Without a valid integer operand it is 0.
    pub fn from_operand(operand: Option<&CosObject>) -> Self {
        operand
            .filter(|operand| operand.cos_type() == CosType::Integer && !operand.is_indirect())
            .and_then(CosObject::integer)
            .map(|mode| mode as i32)
            .filter(|mode| (0..=7).contains(mode))
            .map_or(Self::FILL, RenderingMode)
    }

    pub fn value(self) -> i32 {
        self.0
    }

    pub fn is_fill(self) -> bool {
        matches!(self.0, 0 | 2 | 4 | 6)
    }

    pub fn is_stroke(self) -> bool {
        matches!(self.0, 1 | 2 | 5 | 6)
    }
}

/// The painting parameters of filling or stroking.
#[derive(Debug, Clone)]
pub(crate) struct PaintState {
    pub color_space: Option<Rc<PdColorSpace>>,
    /// The color space under the last pattern, for an uncolored pattern.
    pub pattern_underlying: Option<Rc<PdColorSpace>>,
    pub overprint: bool,
}

/// A clone shares `initial`, everything else is its own.
#[derive(Clone)]
pub(crate) struct GraphicsState {
    pub fill: PaintState,
    pub stroke: PaintState,
    pub rendering_mode: RenderingMode,
    pub font: Option<PdFont>,
    pub overprint_mode: i32,
    /// The state at the start of the content stream. Tiling patterns used in
    /// the stream start with this state and change it for each other.
    pub initial: Option<Rc<RefCell<GraphicsState>>>,
    /// False inside uncolored patterns and glyphs, where color operators are
    /// ignored.
    pub color_operators_enabled: bool,
}

impl GraphicsState {
    pub fn new(handler: &PdResourcesHandler, context: &mut ValidationContext) -> Result<Self> {
        let mut paint = || -> Result<PaintState> {
            let color_space =
                handler.color_space(&"DeviceGray".into(), true, &mut context.caches)?;
            Ok(PaintState {
                color_space: color_space.map(Rc::new),
                pattern_underlying: None,
                overprint: false,
            })
        };
        Ok(GraphicsState {
            fill: paint()?,
            stroke: paint()?,
            rendering_mode: RenderingMode::FILL,
            font: None,
            overprint_mode: 0,
            initial: None,
            color_operators_enabled: true,
        })
    }

    pub fn paint(&self, is_stroke: bool) -> &PaintState {
        if is_stroke { &self.stroke } else { &self.fill }
    }

    pub fn paint_options(&self, is_stroke: bool) -> PaintOptions {
        PaintOptions {
            overprint_mode: self.overprint_mode,
            overprint: self.paint(is_stroke).overprint,
        }
    }

    pub fn paint_mut(&mut self, is_stroke: bool) -> &mut PaintState {
        if is_stroke {
            &mut self.stroke
        } else {
            &mut self.fill
        }
    }

    /// `copyPropertiesFormExtGState`
    pub fn apply(&mut self, state: &PdExtGState, context: &mut ValidationContext) -> Result<()> {
        if let Some(font) = state.font(&mut context.fonts.caches)? {
            self.font = Some(font);
        }
        if let Some(overprint) = state.stroking_overprint_control() {
            self.stroke.overprint = overprint;
        }
        if let Some(overprint) = state.non_stroking_overprint_control() {
            self.fill.overprint = overprint;
        }
        if let Some(mode) = state.overprint_mode() {
            self.overprint_mode = mode as i32;
        }
        Ok(())
    }
}

/// The state a content stream starts with.
#[derive(Clone)]
pub(crate) enum InheritedState {
    /// The defaults, for a page.
    None,
    /// The state of the operator that uses the stream.
    Fixed(Rc<GraphicsState>),
    /// Read only when the stream is parsed, see [`GraphicsState::initial`].
    Shared(Rc<RefCell<GraphicsState>>),
}
