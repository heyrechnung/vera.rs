// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model
// TransparencyBehaviour.java, TransparencyGraphicsState.java

use std::rc::Rc;

use vera_parser::cos::{CosObject, CosType};
use vera_parser::java::JavaHashMap;

use super::char_procs::CharProcs;
use super::graphics_state::RenderingMode;
use super::text_strings;
use crate::model::color::TilingPattern;
use crate::model::x_object::XObject;
use crate::model::{ModelResult, ValidationContext};
use crate::pd::ext_g_state::PdExtGState;

/// The parts of the graphics state that decide about transparency.
#[derive(Clone)]
pub(crate) struct TransparencyState {
    smask: Option<CosObject>,
    blend_mode: Option<CosObject>,
    stroking_alpha: f32,
    non_stroking_alpha: f32,
    /// The last one that was painted.
    pub x_object: Option<XObject>,
    pub fill: Option<Rc<TilingPattern>>,
    pub stroke: Option<Rc<TilingPattern>>,
    pub text: Option<Type3Text>,
}

/// Text in a Type 3 font.
#[derive(Clone)]
pub(crate) struct Type3Text {
    pub char_procs: Rc<CharProcs>,
    pub operand: Option<CosObject>,
}

impl Default for TransparencyState {
    fn default() -> Self {
        TransparencyState {
            smask: None,
            blend_mode: None,
            stroking_alpha: 1.0,
            non_stroking_alpha: 1.0,
            x_object: None,
            fill: None,
            stroke: None,
            text: None,
        }
    }
}

impl TransparencyState {
    /// `copyPropertiesFormExtGState`: a missing `SMask` or `BM` resets the
    /// value, a missing `ca` or `CA` does not.
    pub fn apply(&mut self, state: &PdExtGState) {
        if let Some(smask) = state.cos_smask() {
            self.smask = Some(smask);
        }
        if let Some(blend_mode) = state.cos_bm() {
            self.blend_mode = Some(blend_mode);
        }
        if let Some(alpha) = state.non_stroking_alpha().and_then(|alpha| alpha.real()) {
            self.non_stroking_alpha = alpha as f32;
        }
        if let Some(alpha) = state.stroking_alpha().and_then(|alpha| alpha.real()) {
            self.stroking_alpha = alpha as f32;
        }
    }

    fn has_transparent_parameters(&self) -> bool {
        self.smask
            .as_ref()
            .is_some_and(|smask| smask.cos_type().is_dictionary_based())
            || self.blend_mode.as_ref().is_some_and(is_transparent)
    }
}

fn is_transparent(blend_mode: &CosObject) -> bool {
    let is_other_name = |mode: &CosObject| mode.name().is_some_and(|name| name != "Normal");
    match blend_mode.cos_type() {
        CosType::Name => is_other_name(blend_mode),
        CosType::Array => match blend_mode.direct_base().as_array() {
            Some(array) => array.len() != 1 || is_other_name(&array.at(0)),
            None => false,
        },
        CosType::Null => false,
        _ => !blend_mode.is_empty(),
    }
}

/// Which parts of the state matter to a painting operator.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TransparencyCheck {
    fill: bool,
    stroke: bool,
    x_object: bool,
    color_space: bool,
    font: bool,
}

impl TransparencyCheck {
    /// `None` if the operator paints nothing. An inline image counts only
    /// where `EI` stands alone, otherwise its operator is `BI`.
    pub fn for_operator(name: &str, mode: RenderingMode) -> Option<Self> {
        let paint = |fill, stroke| TransparencyCheck {
            fill,
            stroke,
            color_space: true,
            ..Self::default()
        };
        let fill_only = TransparencyCheck {
            fill: true,
            ..Self::default()
        };
        Some(match name {
            "S" | "s" => paint(false, true),
            "f" | "F" | "f*" => paint(true, false),
            "B" | "B*" | "b" | "b*" => paint(true, true),
            "sh" | "EI" => fill_only,
            "Do" => TransparencyCheck {
                x_object: true,
                ..fill_only
            },
            "Tj" | "'" | "\"" | "TJ" if mode.is_fill() || mode.is_stroke() => TransparencyCheck {
                font: true,
                ..paint(mode.is_fill(), mode.is_stroke())
            },
            _ => return None,
        })
    }

    /// `containsTransparency`: forms, patterns and glyphs are read only if
    /// everything before them is opaque.
    pub fn is_transparent(
        self,
        state: &TransparencyState,
        context: &mut ValidationContext,
    ) -> ModelResult<bool> {
        if state.has_transparent_parameters()
            || self.fill && state.non_stroking_alpha < 1.0
            || self.stroke && state.stroking_alpha < 1.0
        {
            return Ok(true);
        }
        if self.x_object
            && let Some(x_object) = &state.x_object
            && x_object.contains_transparency(context)?
        {
            return Ok(true);
        }
        if self.color_space {
            let fill = state.fill.as_ref().filter(|_| self.fill);
            let stroke = state.stroke.as_ref().filter(|_| self.stroke);
            for pattern in [fill, stroke].into_iter().flatten() {
                if pattern.contains_transparency(context)? {
                    return Ok(true);
                }
            }
        }
        match &state.text {
            Some(text) if self.font => {
                let codes = char_codes(text.operand.as_ref());
                let codes = codes.keys().filter_map(|&code| u8::try_from(code).ok());
                text.char_procs.contains_transparency(codes, context)
            }
            _ => Ok(false),
        }
    }
}

/// `getCharCodes()`: the different bytes in the order of a `HashSet<Byte>`.
/// Java reads them as signed numbers.
fn char_codes(operand: Option<&CosObject>) -> JavaHashMap<i64, ()> {
    let mut codes = JavaHashMap::new();
    for string in text_strings(operand) {
        for &byte in string.as_bytes() {
            codes.insert(i64::from(byte as i8), ());
        }
    }
    codes
}
