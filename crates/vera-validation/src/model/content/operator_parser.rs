// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model OperatorFactory.java,
// OperatorParser.java

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use vera_parser::Result;
use vera_parser::cos::{CosKey, CosObject, CosType, Name};
use vera_parser::limits::Memory;
use vera_parser::parser::{ContentTokens, Instruction, TokenPosition};

use super::char_procs::CharProcs;
use super::content_stream::Content;
use super::graphics_state::{GraphicsState, InheritedState, RenderingMode};
use super::marked_content::{MarkedContent, actual_text_check};
use super::operator::{Details, PaintColorSpaces, Text};
use super::operator_list::OperatorListBuilder;
use super::operator_type::{Action, operator_type};
use super::transparency::{TransparencyCheck, TransparencyState, Type3Text};
use crate::Specification;
use crate::model::color::{ColorSpace, PaintOptions, TilingPattern, painted_color_space};
use crate::model::font::{GlyphContent, font_object, type3_font_object};
use crate::model::x_object::{XObject, x_object};
use crate::model::{ModelResult, ValidationContext};
use crate::pd::color::{PdColorSpace, PdColorSpaceKind};
use crate::pd::image::PdXObject;
use crate::pd::resources::PdResourcesHandler;
use crate::pd::structure::StructureElementAccessObject;

/// Estimated bytes of a saved graphics state.
const STATE_BYTES: usize = 600;

/// The operands of an operator, still encoded.
#[derive(Clone, Copy)]
struct Operands<'a> {
    tokens: &'a ContentTokens,
    instruction: &'a Instruction<'a>,
}

impl Operands<'_> {
    fn decode(self) -> Vec<CosObject> {
        self.tokens.operands(self.instruction)
    }
}

pub(super) struct OperatorParser {
    handler: Rc<PdResourcesHandler>,
    access: Rc<StructureElementAccessObject>,
    state: Rc<GraphicsState>,
    transparency: Rc<TransparencyState>,
    saved_states: Vec<(Rc<GraphicsState>, Rc<TransparencyState>)>,
    saved_state_memory: Memory,
    marked_content: Vec<MarkedContent>,
    /// For the text operators in the current marked content.
    glyph_content: Option<Rc<GlyphContent<ValidationContext>>>,
    operators: OperatorListBuilder,
    /// The XObjects painted so far, with the graphics state they started with.
    x_objects: HashMap<CosKey, (Rc<GraphicsState>, XObject)>,
    /// Tiling patterns that an operator of the model uses.
    patterns: HashSet<CosKey>,
    contains_transparency: bool,
}

impl OperatorParser {
    pub fn new(
        handler: &Rc<PdResourcesHandler>,
        inherited: &InheritedState,
        access: &Rc<StructureElementAccessObject>,
        context: &mut ValidationContext,
    ) -> Result<Self> {
        let mut state = match inherited {
            InheritedState::None => GraphicsState::new(handler, context)?,
            InheritedState::Fixed(state) => GraphicsState::clone(state),
            InheritedState::Shared(state) => state.borrow().clone(),
        };
        state.initial = Some(Rc::new(RefCell::new(state.clone())));
        Ok(OperatorParser {
            handler: Rc::clone(handler),
            access: Rc::clone(access),
            state: Rc::new(state),
            transparency: Rc::default(),
            saved_states: Vec::new(),
            saved_state_memory: Memory::new(context.document.budget()),
            marked_content: Vec::new(),
            glyph_content: None,
            operators: OperatorListBuilder::default(),
            x_objects: HashMap::new(),
            patterns: HashSet::new(),
            contains_transparency: false,
        })
    }

    /// `operatorsFromTokens`
    pub fn parse(
        mut self,
        tokens: ContentTokens,
        context: &mut ValidationContext,
    ) -> ModelResult<Content> {
        let mut position = TokenPosition::default();
        let mut number = 0;
        while let Some(instruction) = tokens.next_instruction(&mut position) {
            match operator_type(instruction.operator) {
                None | Some((_, Action::List)) => self.operators.list(),
                Some((object_type, action)) => {
                    let operands = Operands {
                        tokens: &tokens,
                        instruction: &instruction,
                    };
                    let details = self.details(action, operands, context)?;
                    let memory = tokens.memory();
                    self.operators
                        .list_with_details(number, object_type, details, memory)?;
                }
            }
            // checked even if the result is known, which reads forms and patterns
            let mode = self.state.rendering_mode;
            if let Some(check) = TransparencyCheck::for_operator(instruction.operator, mode)
                && check.is_transparent(&self.transparency, context)?
            {
                self.contains_transparency = true;
            }
            number += 1;
        }
        Ok(Content {
            operators: Some(Rc::new(self.operators.finish(tokens))),
            contains_transparency: self.contains_transparency,
        })
    }

    /// `None` if the operator is not part of the model.
    fn details(
        &mut self,
        action: Action,
        operands: Operands,
        context: &mut ValidationContext,
    ) -> ModelResult<Option<Details>> {
        let details = match action {
            Action::ListColor
            | Action::SelectDeviceColor { .. }
            | Action::SelectColorSpace { .. }
            | Action::SelectColorOrPattern { .. }
            | Action::PaintShading
                if !self.state.color_operators_enabled =>
            {
                return Ok(None);
            }
            Action::List | Action::ListColor => Details::None,
            Action::SelectDeviceColor { .. }
            | Action::SelectColorSpace { .. }
            | Action::SelectColorOrPattern { .. } => {
                let operands = operands.decode();
                self.select_color(action, last_name(&operands), context)?
            }
            Action::ApplyExtGState => {
                let operands = operands.decode();
                let state = match last_name(&operands) {
                    Some(name) => self.handler.ext_g_state(name, &mut context.caches)?,
                    None => None,
                };
                if let Some(state) = &state {
                    Rc::make_mut(&mut self.state).apply(state, context)?;
                    Rc::make_mut(&mut self.transparency).apply(state);
                }
                Details::ExtGState(state)
            }
            Action::SetFont => {
                let operands = operands.decode();
                let font = match operands.first().and_then(CosObject::as_name) {
                    Some(name) => {
                        let fonts = &mut context.fonts.caches;
                        self.handler.font(name, &mut context.caches, fonts)?
                    }
                    None => None,
                };
                Rc::make_mut(&mut self.state).font = font;
                Details::None
            }
            Action::SetRenderingMode => {
                let mode = RenderingMode::from_operand(operands.decode().first());
                Rc::make_mut(&mut self.state).rendering_mode = mode;
                Details::None
            }
            Action::ShowText => Details::Text(Box::new(self.text(operands, context)?)),
            Action::PaintPath { fill, stroke } => {
                Details::Paint(self.paint_color_spaces(fill, stroke, context)?)
            }
            Action::PaintShading => {
                let operands = operands.decode();
                Details::Shading(match last_name(&operands) {
                    Some(name) => self.handler.shading(name, &mut context.caches)?,
                    None => None,
                })
            }
            Action::PaintXObject => {
                let operands = operands.decode();
                let found = match last_name(&operands) {
                    Some(name) => self.handler.x_object(name, &mut context.caches)?,
                    None => None,
                };
                let x_object = match found {
                    Some(found) => {
                        let object = self.painted_x_object(found, context)?;
                        Rc::make_mut(&mut self.transparency).x_object = Some(object.clone());
                        Some(object)
                    }
                    None => None,
                };
                Details::XObject(x_object)
            }
            Action::SaveState => {
                let saved = (Rc::clone(&self.state), Rc::clone(&self.transparency));
                self.saved_states.push(saved);
                let bytes = self.saved_states.len() * STATE_BYTES;
                self.saved_state_memory.grow_to(bytes)?;
                Details::None
            }
            Action::RestoreState => {
                if let Some((state, transparency)) = self.saved_states.pop() {
                    self.state = state;
                    self.transparency = transparency;
                }
                Details::None
            }
            Action::BeginMarkedContent => {
                self.begin_marked_content(None, 0, false);
                Details::Properties(None)
            }
            Action::BeginMarkedContentWithProperties => {
                let operands = operands.decode();
                if context.flavour.specification() == Specification::Iso19005_3 {
                    self.register_associated_files(&operands, context)?;
                }
                let properties = self.properties(operands.last(), context)?;
                let is_shared = last_name(&operands).is_some();
                let id = match &properties {
                    Some(properties) => context.content.properties_id(properties, is_shared),
                    None => 0,
                };
                let is_local = properties.is_some() && !is_shared;
                self.begin_marked_content(properties.as_ref(), id, is_local);
                properties_details(&operands, properties)
            }
            Action::EndMarkedContent => {
                self.marked_content.pop();
                self.glyph_content = None;
                Details::Properties(None)
            }
            Action::MarkPointWithProperties => {
                let operands = operands.decode();
                let properties = self.properties(operands.last(), context)?;
                properties_details(&operands, properties)
            }
            Action::DisableColorOperators => {
                Rc::make_mut(&mut self.state).color_operators_enabled = false;
                Details::None
            }
            Action::InlineImage => {
                let operands = operands.decode();
                let Some(parameters) = operands
                    .last()
                    .filter(|parameters| parameters.cos_type() == CosType::Dictionary)
                else {
                    return Ok(None);
                };
                let is_mask = parameters.boolean_key("IM") == Some(true);
                if !self.state.color_operators_enabled && !is_mask {
                    return Ok(None);
                }
                Details::InlineImage {
                    handler: Rc::clone(&self.handler),
                    fill: self.state.fill.color_space.clone(),
                }
            }
        };
        Ok(Some(details))
    }

    /// The object that was painted before if the graphics state is unchanged.
    fn painted_x_object(
        &mut self,
        found: PdXObject,
        context: &mut ValidationContext,
    ) -> Result<XObject> {
        let Some(key) = found.key() else {
            return x_object(found, &self.handler, &self.state, context);
        };
        let known = self.x_objects.get(&key);
        if let Some((state, object)) = known
            && Rc::ptr_eq(state, &self.state)
        {
            return Ok(object.clone());
        }
        let object = x_object(found, &self.handler, &self.state, context)?;
        if known.is_some()
            && let XObject::Form(form) = &object
        {
            form.set_repeated();
        }
        let entry = (Rc::clone(&self.state), object.clone());
        self.x_objects.insert(key, entry);
        Ok(object)
    }

    /// Notes the patterns of one operator.
    fn use_patterns(&mut self, patterns: [&Option<Rc<TilingPattern>>; 2], is_in_model: bool) {
        let mut keys = Vec::new();
        for pattern in patterns.into_iter().flatten() {
            let Some(key) = pattern.key() else {
                continue;
            };
            if !is_in_model || self.patterns.contains(&key) {
                pattern.set_repeated();
            }
            keys.push(key);
        }
        if is_in_model {
            self.patterns.extend(keys);
        }
    }

    fn select_color(
        &mut self,
        action: Action,
        name: Option<&Name>,
        context: &mut ValidationContext,
    ) -> ModelResult<Details> {
        let caches = &mut context.caches;
        let state = Rc::make_mut(&mut self.state);
        let stroke = match action {
            Action::SelectDeviceColor { space, stroke } => {
                let color_space = self.handler.color_space(&space.into(), true, caches)?;
                let color_space = color_space.unwrap_or_else(|| match space {
                    "DeviceGray" => PdColorSpace::device_gray(),
                    "DeviceRGB" => PdColorSpace::device_rgb(),
                    _ => PdColorSpace::device_cmyk(),
                });
                state.paint_mut(stroke).color_space = Some(Rc::new(color_space));
                stroke
            }
            Action::SelectColorSpace { stroke } => {
                let color_space = match name {
                    Some(name) => self.handler.color_space(name, true, caches)?,
                    None => None,
                };
                state.paint_mut(stroke).color_space = color_space.map(Rc::new);
                stroke
            }
            Action::SelectColorOrPattern { stroke } => {
                let paint = state.paint_mut(stroke);
                let current = paint.color_space.as_deref().map(PdColorSpace::kind);
                if let Some(PdColorSpaceKind::Pattern(current)) = current {
                    let underlying = current.underlying_color_space().cloned().map(Rc::new);
                    let pattern = match name {
                        Some(name) => self.handler.pattern(name, caches)?,
                        None => None,
                    };
                    paint.pattern_underlying = underlying;
                    paint.color_space = pattern.map(Rc::new);
                }
                stroke
            }
            _ => return Ok(Details::None),
        };
        let color_space = painted_color_space(
            self.state.paint(stroke).color_space.as_deref(),
            &self.handler,
            PaintOptions::default(),
            &self.state,
            context,
        )?;
        let pattern = color_space.as_ref().and_then(ColorSpace::tiling_pattern);
        self.use_patterns([&pattern, &None], true);
        Ok(Details::ColorSpace(
            color_space.map(ColorSpace::into_object),
        ))
    }

    /// The color spaces of an operator that paints. Where color operators are
    /// disabled they still count for transparency.
    fn paint_color_spaces(
        &mut self,
        fill: bool,
        stroke: bool,
        context: &mut ValidationContext,
    ) -> ModelResult<PaintColorSpaces> {
        let fill = self.paint_color_space(fill, false, context)?;
        let stroke = self.paint_color_space(stroke, true, context)?;
        let fill_pattern = fill.as_ref().and_then(ColorSpace::tiling_pattern);
        let stroke_pattern = stroke.as_ref().and_then(ColorSpace::tiling_pattern);
        let is_in_model = self.state.color_operators_enabled;
        self.use_patterns([&fill_pattern, &stroke_pattern], is_in_model);
        let current = &self.transparency;
        let has_pattern = fill_pattern.is_some() || stroke_pattern.is_some();
        if has_pattern || current.fill.is_some() || current.stroke.is_some() {
            let transparency = Rc::make_mut(&mut self.transparency);
            transparency.fill = fill_pattern;
            transparency.stroke = stroke_pattern;
        }
        if !self.state.color_operators_enabled {
            return Ok(PaintColorSpaces::default());
        }
        Ok(PaintColorSpaces {
            fill: fill.map(ColorSpace::into_object),
            stroke: stroke.map(ColorSpace::into_object),
        })
    }

    fn paint_color_space(
        &self,
        is_used: bool,
        is_stroke: bool,
        context: &mut ValidationContext,
    ) -> ModelResult<Option<ColorSpace>> {
        if !is_used {
            return Ok(None);
        }
        let paint = self.state.paint(is_stroke);
        painted_color_space(
            paint.color_space.as_deref(),
            &self.handler,
            self.state.paint_options(is_stroke),
            &self.state,
            context,
        )
    }

    fn text(&mut self, operands: Operands, context: &mut ValidationContext) -> ModelResult<Text> {
        let mode = self.state.rendering_mode;
        let color_spaces = self.paint_color_spaces(mode.is_fill(), mode.is_stroke(), context)?;
        let font = self.state.font.clone();
        let mut type3 = None;
        let font_object = match font.as_ref().filter(|font| font.as_type3().is_some()) {
            Some(font) => {
                let state = Rc::clone(&self.state);
                let char_procs = Rc::new(CharProcs::new(font, &self.handler, state, context));
                type3 = Some(Rc::clone(&char_procs));
                let char_strings = Rc::new(move |context: &mut ValidationContext| {
                    char_procs.char_strings(context)
                });
                type3_font_object(font, mode.value(), char_strings)
            }
            None => font_object(font.as_ref(), mode.value(), context)?,
        };
        if type3.is_some() || self.transparency.text.is_some() {
            let transparency = Rc::make_mut(&mut self.transparency);
            transparency.text = type3.map(|char_procs| Type3Text {
                char_procs,
                operand: operands.decode().into_iter().next(),
            });
        }
        Ok(Text {
            color_spaces,
            font,
            font_object,
            mode,
            glyphs: self.glyph_content(),
        })
    }

    fn glyph_content(&mut self) -> Rc<GlyphContent<ValidationContext>> {
        let marked_content = self.marked_content.last().copied();
        let content = self.glyph_content.get_or_insert_with(|| {
            Rc::new(GlyphContent {
                marked_content: marked_content.map(|marked_content| marked_content.id),
                is_marked_content_local: marked_content.is_some_and(|content| content.is_local),
                structure_element_hash: self.access.hash_code(),
                is_real_content: false,
                actual_text_present: actual_text_check(marked_content, Rc::clone(&self.access)),
            })
        });
        Rc::clone(content)
    }

    fn begin_marked_content(&mut self, properties: Option<&CosObject>, id: u64, is_local: bool) {
        let parent = self.marked_content.last();
        let marked_content = MarkedContent::new(properties, id, is_local, parent);
        self.marked_content.push(marked_content);
        self.glyph_content = None;
    }

    /// `initializePropertiesDict`: a dictionary, or a name in the resources.
    fn properties(
        &self,
        operand: Option<&CosObject>,
        context: &mut ValidationContext,
    ) -> Result<Option<CosObject>> {
        let Some(operand) = operand else {
            return Ok(None);
        };
        let properties = match operand.as_name() {
            Some(name) => self.handler.properties(name, &mut context.caches)?,
            None => Some(operand.clone()),
        };
        Ok(properties
            .map(|properties| properties.direct_base())
            .filter(|properties| properties.cos_type() == CosType::Dictionary))
    }

    /// `checkAFKey`: the array that `/AF /name BDC` refers to.
    fn register_associated_files(
        &self,
        operands: &[CosObject],
        context: &mut ValidationContext,
    ) -> Result<()> {
        let [.., tag, key] = operands else {
            return Ok(());
        };
        let (Some(tag), Some(key)) = (tag.as_name(), key.as_name()) else {
            return Ok(());
        };
        if tag == "AF"
            && let Some(files) = self.handler.properties(key, &mut context.caches)?
            && files.cos_type() == CosType::Array
        {
            context.associated_files.register(&files);
        }
        Ok(())
    }
}

/// A property dictionary among the operands is not kept a second time.
fn properties_details(operands: &[CosObject], properties: Option<CosObject>) -> Details {
    if last_name(operands).is_none() && properties.is_some() {
        Details::OperandProperties
    } else {
        Details::Properties(properties)
    }
}

fn last_name(operands: &[CosObject]) -> Option<&Name> {
    operands.last()?.as_name()
}
