// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: the classes of the package
// org.verapdf.gf.model.impl.operator in validation-model

use std::rc::Rc;

use vera_parser::cos::{CosObject, CosType};

use super::graphics_state::RenderingMode;
use super::marked_content::string_attribute;
use crate::model::color::{ext_g_state_object, shading_object};
use crate::model::common::{optional_link, unknown_link, unknown_property};
use crate::model::font::{GlyphContent, used_glyphs};
use crate::model::x_object::{XObject, inline_image_object};
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value, cos};
use crate::pd::color::PdColorSpace;
use crate::pd::ext_g_state::PdExtGState;
use crate::pd::font::PdFont;
use crate::pd::pattern::PdShading;
use crate::pd::resources::PdResourcesHandler;

/// One operator of a content stream with its operands.
pub(super) struct Operator {
    pub object_type: &'static str,
    pub operands: Vec<CosObject>,
    pub details: Rc<Details>,
}

/// What was known about the operator when it was read.
pub(super) enum Details {
    None,
    Unknown(Box<str>),
    /// The number of saved states after `q`.
    NestingLevel(i64),
    /// An operator that selects a color, with the color space from then on.
    ColorSpace(Option<Object>),
    Paint(PaintColorSpaces),
    Text(Box<Text>),
    /// The property dictionary of marked content.
    Properties(Option<CosObject>),
    /// The last operand is the property dictionary of marked content.
    OperandProperties,
    ExtGState(Option<PdExtGState>),
    Shading(Option<PdShading>),
    XObject(Option<XObject>),
    InlineImage {
        handler: Rc<PdResourcesHandler>,
        fill: Option<Rc<PdColorSpace>>,
    },
}

/// Estimated bytes of a color space, property dictionary or graphics state.
const DETAILS_BYTES: usize = 200;
const TEXT_BYTES: usize = 500;
const X_OBJECT_BYTES: usize = 1000;

impl Details {
    pub fn estimated_bytes(&self) -> usize {
        match self {
            Details::None | Details::OperandProperties => 0,
            Details::Text(_) => TEXT_BYTES,
            Details::XObject(_) => X_OBJECT_BYTES,
            _ => DETAILS_BYTES,
        }
    }

    /// Whether both share all their objects. Can be false for equal details.
    pub fn is_same(&self, other: &Details) -> bool {
        match (self, other) {
            (Details::None, Details::None)
            | (Details::OperandProperties, Details::OperandProperties) => true,
            (Details::ColorSpace(a), Details::ColorSpace(b)) => is_same_object(a, b),
            (Details::Paint(a), Details::Paint(b)) => a.is_same(b),
            (Details::Text(a), Details::Text(b)) => a.is_same(b),
            (Details::Properties(a), Details::Properties(b)) => match (a, b) {
                (Some(a), Some(b)) => a.same_object(b),
                (None, None) => true,
                _ => false,
            },
            (Details::ExtGState(Some(a)), Details::ExtGState(Some(b))) => {
                a.object().same_object(b.object())
            }
            (Details::Shading(Some(a)), Details::Shading(Some(b))) => {
                a.object().same_object(b.object())
            }
            (Details::XObject(Some(a)), Details::XObject(Some(b))) => {
                Rc::ptr_eq(&a.object(), &b.object())
            }
            (
                Details::InlineImage { handler, fill },
                Details::InlineImage {
                    handler: other_handler,
                    fill: other_fill,
                },
            ) => {
                Rc::ptr_eq(handler, other_handler)
                    && match (fill, other_fill) {
                        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                        (None, None) => true,
                        _ => false,
                    }
            }
            _ => false,
        }
    }
}

fn is_same_object(a: &Option<Object>, b: &Option<Object>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

#[derive(Default)]
pub(super) struct PaintColorSpaces {
    pub fill: Option<Object>,
    pub stroke: Option<Object>,
}

pub(super) struct Text {
    pub color_spaces: PaintColorSpaces,
    pub font: Option<PdFont>,
    pub font_object: Object,
    pub mode: RenderingMode,
    pub glyphs: Rc<GlyphContent<ValidationContext>>,
}

impl PaintColorSpaces {
    fn is_same(&self, other: &PaintColorSpaces) -> bool {
        is_same_object(&self.fill, &other.fill) && is_same_object(&self.stroke, &other.stroke)
    }
}

impl Text {
    fn is_same(&self, other: &Text) -> bool {
        let is_same_font = match (&self.font, &other.font) {
            (Some(font), Some(other)) => font.is_same(other),
            (None, None) => true,
            _ => false,
        };
        is_same_font
            && self.color_spaces.is_same(&other.color_spaces)
            && Rc::ptr_eq(&self.font_object, &other.font_object)
            && self.mode == other.mode
            && Rc::ptr_eq(&self.glyphs, &other.glyphs)
    }
}

impl Operator {
    /// The operand `distance` places before the last one.
    fn operand_from_end(&self, distance: usize) -> Option<&CosObject> {
        let index = self.operands.len().checked_sub(distance + 1)?;
        self.operands.get(index)
    }

    fn typed_operand_from_end(&self, distance: usize, cos_type: CosType) -> Option<&CosObject> {
        self.operand_from_end(distance)
            .filter(|operand| operand.cos_type() == cos_type)
    }

    fn number(&self, distance: usize) -> Links {
        let number = self
            .operand_from_end(distance)
            .filter(|operand| operand.cos_type().is_number());
        optional_link(number.map(cos::number))
    }

    /// `getLastInteger()`
    fn last_integer(&self) -> Links {
        optional_link(
            self.typed_operand_from_end(0, CosType::Integer)
                .map(cos::number),
        )
    }

    fn name(&self, distance: usize) -> Links {
        let name = self.operand_from_end(distance).and_then(CosObject::name);
        optional_link(name.map(|name| cos::name(&name)))
    }

    /// `getListOfNumbers()`: arrays are flattened, and an item of an array that
    /// is no number stays as null.
    fn numbers(&self) -> Links {
        let mut numbers = Vec::new();
        for operand in &self.operands {
            if operand.cos_type().is_number() {
                numbers.push(Some(cos::number(operand)));
            } else if let Some(array) = operand.as_array() {
                numbers.extend(array.items().iter().map(|item| {
                    let is_number = item.cos_type().is_number();
                    is_number.then(|| cos::number(item))
                }));
            }
        }
        Ok(numbers)
    }

    /// `getColorValues()`
    fn color_values(&self) -> Links {
        let numbers = self
            .operands
            .iter()
            .filter(|operand| operand.cos_type().is_number());
        Ok(numbers.map(|number| Some(cos::number(number))).collect())
    }

    fn string(&self) -> Links {
        let string = self.operand_from_end(0).and_then(CosObject::as_string);
        optional_link(string.map(cos::string))
    }

    /// `getSpecialNumber`: the numbers of the operator `"`.
    fn spacing(&self, distance: usize) -> Links {
        if self.operands.len() < 3 {
            return Ok(Vec::new());
        }
        self.number(distance)
    }

    fn tag(&self) -> Links {
        match self.object_type {
            "Op_BMC" | "Op_MP" => self.name(0),
            _ => self.name(1),
        }
    }

    fn properties(&self) -> Option<&CosObject> {
        match &*self.details {
            Details::Properties(properties) => properties.as_ref(),
            Details::OperandProperties => self.operand_from_end(0),
            _ => None,
        }
    }

    fn property_string(
        &self,
        name: &str,
        create: impl FnOnce(&vera_parser::cos::CosString) -> Object,
    ) -> Links {
        let Some(properties) = self.properties() else {
            return Ok(Vec::new());
        };
        let value = string_attribute(properties, name)?;
        optional_link(value.as_ref().and_then(CosObject::as_string).map(create))
    }

    /// Unlike the other strings the language can be a reference.
    fn language(&self) -> Links {
        let language = self
            .properties()
            .and_then(|properties| properties.key("Lang"))
            .map(|language| language.direct_base());
        optional_link(
            language
                .as_ref()
                .and_then(CosObject::as_string)
                .map(cos::lang),
        )
    }

    fn paint_color_space(&self, is_stroke: bool) -> Links {
        let color_spaces = match &*self.details {
            Details::Paint(color_spaces) => color_spaces,
            Details::Text(text) => &text.color_spaces,
            _ => return Ok(Vec::new()),
        };
        optional_link(if is_stroke {
            color_spaces.stroke.clone()
        } else {
            color_spaces.fill.clone()
        })
    }
}

impl ModelObject<ValidationContext> for Operator {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match (name, &*self.details) {
            ("name", Details::Unknown(operator)) => Ok(Some(operator.to_string()).into()),
            ("nestingLevel", Details::NestingLevel(level)) => Ok(Some(*level).into()),
            _ => unknown_property(self.object_type, name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "flatness"
            | "lineWidth"
            | "miterLimit"
            | "dashPhase"
            | "charSpace"
            | "wordSpace"
            | "leading"
            | "rise"
            | "scale"
            | "size"
            | "verticalOffset"
            | "verticalDisplacement" => self.number(0),
            "horizontalOffset" | "horizontalDisplacement" => self.number(1),
            "characterSpacing" => self.spacing(1),
            "wordSpacing" => self.spacing(2),
            "lineCap" | "lineJoin" => self.last_integer(),
            "point" | "rectBox" | "controlPoints" | "matrix" => self.numbers(),
            "colorValues" => self.color_values(),
            "patternName" => self.name(0),
            "fontName" => self.name(1),
            "dashArray" => optional_link(
                self.typed_operand_from_end(1, CosType::Array)
                    .map(cos::array),
            ),
            "specialStrings" => optional_link(
                self.typed_operand_from_end(0, CosType::Array)
                    .map(cos::array),
            ),
            "showString" => self.string(),
            "renderingIntent" => {
                let intent = self.operand_from_end(0).and_then(CosObject::name);
                optional_link(intent.map(|intent| cos::rendering_intent(&intent)))
            }
            "tag" => self.tag(),
            "properties" => optional_link(self.properties().map(cos::dictionary)),
            "actualText" => self.property_string("ActualText", cos::actual_text),
            "alt" => self.property_string("Alt", cos::alt),
            "Lang" => self.language(),
            "fillCS" => self.paint_color_space(false),
            "strokeCS" => self.paint_color_space(true),
            "inlineImageDictionary" => optional_link(
                self.typed_operand_from_end(0, CosType::Dictionary)
                    .map(cos::dictionary),
            ),
            _ => self.detail_objects(name, context),
        }
    }
}

impl Operator {
    fn detail_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match (name, &*self.details) {
            ("colorSpace", Details::ColorSpace(color_space)) => optional_link(color_space.clone()),
            ("extGState", Details::ExtGState(state)) => optional_link(
                state
                    .as_ref()
                    .map(|state| ext_g_state_object(state.clone())),
            ),
            ("shading", Details::Shading(shading)) => optional_link(
                shading
                    .as_ref()
                    .map(|shading| shading_object(shading.clone())),
            ),
            ("xObject", Details::XObject(x_object)) => {
                optional_link(x_object.as_ref().map(XObject::object))
            }
            ("inlineImage", Details::InlineImage { handler, fill }) => {
                // the operands before `BI` count as well, normally there are none
                let parameters = self.operands.first().cloned().unwrap_or_default();
                optional_link(Some(inline_image_object(parameters, handler, fill.clone())))
            }
            ("font", Details::Text(text)) => optional_link(Some(Rc::clone(&text.font_object))),
            ("usedGlyphs", Details::Text(text)) => match &text.font {
                Some(font) => {
                    let operand = self.operands.first();
                    let mode = text.mode.value();
                    let glyphs = used_glyphs(font, operand, mode, &text.glyphs, context)?;
                    Ok(glyphs.into_iter().map(Some).collect())
                }
                None => Ok(Vec::new()),
            },
            _ => unknown_link(self.object_type, name),
        }
    }
}
