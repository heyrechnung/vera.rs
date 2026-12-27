// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model
// ColorSpaceFactory.java, GFPDCalGray.java, GFPDCalRGB.java, GFPDColorSpace.java,
// GFPDDeviceCMYK.java, GFPDDeviceGray.java, GFPDDeviceRGB.java,
// GFPDEmptyColorSpace.java, GFPDICCBased.java, GFPDICCBasedCMYK.java,
// GFPDIndexed.java, GFPDLab.java

use std::rc::Rc;

use super::device_n::DeviceN;
use super::icc_profile::icc_input_profile;
use super::pattern::{TilingPattern, shading_pattern_object};
use super::separation::Separation;
use crate::model::common::{object_id, optional_link, unknown_link, unknown_property};
use crate::model::content::GraphicsState;
use crate::model::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use crate::pd::color::{ColorSpaceId, PdColorSpace, PdColorSpaceKind, PdIccBased};
use crate::pd::pattern::PdPattern;
use crate::pd::resources::PdResourcesHandler;

/// The object of the model for a color space.
pub(crate) enum ColorSpace {
    TilingPattern(Rc<TilingPattern>),
    Other(Object),
}

impl ColorSpace {
    pub fn into_object(self) -> Object {
        match self {
            ColorSpace::TilingPattern(pattern) => pattern,
            ColorSpace::Other(object) => object,
        }
    }

    pub fn tiling_pattern(&self) -> Option<Rc<TilingPattern>> {
        match self {
            ColorSpace::TilingPattern(pattern) => Some(Rc::clone(pattern)),
            ColorSpace::Other(_) => None,
        }
    }
}

/// How a painting operator uses the color space.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct PaintOptions {
    /// `OPM`
    pub overprint_mode: i32,
    /// `OP` or `op`
    pub overprint: bool,
}

/// `getColorSpace(PDColorSpace)`: outside of a content stream. The result is
/// `None` only for the color space `Pattern` without a pattern.
pub(crate) fn color_space_object(
    color_space: Option<&PdColorSpace>,
    context: &mut ValidationContext,
) -> ModelResult<Option<Object>> {
    let handler = context.caches.empty_handler();
    let color_space = create(
        color_space,
        &handler,
        PaintOptions::default(),
        None,
        context,
    )?;
    Ok(color_space.map(ColorSpace::into_object))
}

/// The link to a color space where an absent one gives no object.
pub(crate) fn optional_color_space(
    color_space: Option<&PdColorSpace>,
    context: &mut ValidationContext,
) -> Links {
    match color_space {
        Some(color_space) => Ok(vec![color_space_object(Some(color_space), context)?]),
        None => Ok(Vec::new()),
    }
}

/// `getColorSpace` as the operators of a content stream call it.
pub(crate) fn painted_color_space(
    color_space: Option<&PdColorSpace>,
    handler: &PdResourcesHandler,
    options: PaintOptions,
    state: &GraphicsState,
    context: &mut ValidationContext,
) -> ModelResult<Option<ColorSpace>> {
    create(color_space, handler, options, Some(state), context)
}

fn create(
    color_space: Option<&PdColorSpace>,
    handler: &PdResourcesHandler,
    options: PaintOptions,
    state: Option<&GraphicsState>,
    context: &mut ValidationContext,
) -> ModelResult<Option<ColorSpace>> {
    let Some(color_space) = color_space else {
        return Ok(Some(ColorSpace::Other(Rc::new(EmptyColorSpace))));
    };
    if let PdColorSpaceKind::Pattern(pattern) = color_space.kind() {
        return Ok(match pattern {
            PdPattern::Unspecified { .. } => None,
            PdPattern::Tiling(pattern) => {
                let resources = pattern.resources(&mut context.caches);
                let handler = handler.extended_resources(resources, &mut context.caches);
                let pattern =
                    TilingPattern::new(pattern.clone(), Rc::new(handler), state, context)?;
                Some(ColorSpace::TilingPattern(Rc::new(pattern)))
            }
            PdPattern::Shading(pattern) => {
                Some(ColorSpace::Other(shading_pattern_object(pattern.clone())))
            }
        });
    }
    let key = cache_key(color_space, options);
    if let Some(object) = context.content.color_spaces.get(&key) {
        return Ok(Some(ColorSpace::Other(Rc::clone(object))));
    }
    let object = create_basic(color_space, options, context)?;
    context.content.color_spaces.insert(key, Rc::clone(&object));
    Ok(Some(ColorSpace::Other(object)))
}

/// Whether the object for a color space can be had without any effect.
pub(crate) fn is_known_color_space(
    color_space: Option<&PdColorSpace>,
    options: PaintOptions,
    context: &ValidationContext,
) -> bool {
    color_space.is_none_or(|color_space| {
        let key = cache_key(color_space, options);
        context.content.color_spaces.contains_key(&key)
    })
}

/// The overprint parameters only matter for ICC based CMYK.
fn cache_key(color_space: &PdColorSpace, options: PaintOptions) -> (ColorSpaceId, i32, bool) {
    let is_icc_based = matches!(color_space.kind(), PdColorSpaceKind::IccBased(_));
    let options = if is_icc_based && color_space.number_of_components() == 4 {
        options
    } else {
        PaintOptions::default()
    };
    (color_space.id(), options.overprint_mode, options.overprint)
}

fn create_basic(
    color_space: &PdColorSpace,
    options: PaintOptions,
    context: &mut ValidationContext,
) -> ModelResult<Object> {
    let object_type = match color_space.kind() {
        PdColorSpaceKind::Separation(separation) => {
            return Ok(Rc::new(Separation::new(color_space, separation, context)));
        }
        PdColorSpaceKind::DeviceN(device_n) => {
            return Ok(Rc::new(DeviceN::new(color_space, device_n)?));
        }
        PdColorSpaceKind::IccBased(icc_based) => {
            // Java compares the number of components, which can fail
            icc_based.alternate(&mut context.caches)?;
            if color_space.number_of_components() == 4 {
                return Ok(Rc::new(IccBasedCmyk {
                    icc_based: icc_based.clone(),
                    options,
                }));
            }
            "PDICCBased"
        }
        PdColorSpaceKind::DeviceGray => "PDDeviceGray",
        PdColorSpaceKind::DeviceRgb => "PDDeviceRGB",
        PdColorSpaceKind::DeviceCmyk => "PDDeviceCMYK",
        PdColorSpaceKind::CalGray(_) => "PDCalGray",
        PdColorSpaceKind::CalRgb(_) => "PDCalRGB",
        PdColorSpaceKind::Lab(_) => "PDLab",
        PdColorSpaceKind::Indexed(_) => "PDIndexed",
        PdColorSpaceKind::Pattern(_) => "PDPattern",
    };
    Ok(Rc::new(BasicColorSpace {
        object_type,
        color_space: color_space.clone(),
    }))
}

pub(super) fn number_of_components(color_space: &PdColorSpace) -> ModelResult<Value> {
    Ok(Some(i64::from(color_space.number_of_components())).into())
}

/// `GFPDEmptyColorSpace`
struct EmptyColorSpace;

impl ModelObject<ValidationContext> for EmptyColorSpace {
    fn object_type(&self) -> &'static str {
        "PDDeviceGray"
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "nrComponents" => Ok(Value::Null),
            _ => unknown_property(self.object_type(), name),
        }
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        unknown_link(self.object_type(), name)
    }
}

struct BasicColorSpace {
    object_type: &'static str,
    color_space: PdColorSpace,
}

impl ModelObject<ValidationContext> for BasicColorSpace {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn id(&self) -> Option<String> {
        object_id(&self.color_space.object(), self.object_type)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "nrComponents" => number_of_components(&self.color_space),
            _ => unknown_property(self.object_type, name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match (name, self.color_space.kind()) {
            ("base", PdColorSpaceKind::Indexed(indexed)) => {
                let base = indexed.base(&mut context.caches)?;
                optional_link(color_space_object(base.as_ref(), context)?)
            }
            ("iccProfile", PdColorSpaceKind::IccBased(icc_based)) => {
                icc_profile_link(icc_based, context)
            }
            _ => unknown_link(self.object_type, name),
        }
    }
}

fn icc_profile_link(icc_based: &PdIccBased, context: &mut ValidationContext) -> Links {
    match icc_based.icc_profile() {
        Some(profile) => optional_link(Some(icc_input_profile(profile.clone(), context)?)),
        None => Ok(Vec::new()),
    }
}

const ICC_BASED_CMYK: &str = "PDICCBasedCMYK";

/// An ICC based color space with four components.
struct IccBasedCmyk {
    icc_based: PdIccBased,
    options: PaintOptions,
}

impl ModelObject<ValidationContext> for IccBasedCmyk {
    fn object_type(&self) -> &'static str {
        ICC_BASED_CMYK
    }

    /// A direct object has an ID here as well, it starts with "null".
    fn id(&self) -> Option<String> {
        let id = object_id(self.icc_based.object(), ICC_BASED_CMYK);
        let id = id.as_deref().unwrap_or("null");
        let PaintOptions {
            overprint_mode,
            overprint,
        } = self.options;
        Some(format!("{id} {overprint_mode} {overprint}"))
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        let current = context.content.current_transparency_color_space();
        let current = match current.map(PdColorSpace::kind) {
            Some(PdColorSpaceKind::IccBased(current)) => Some(current),
            _ => None,
        };
        match name {
            "nrComponents" => Ok(Some(i64::from(self.icc_based.number_of_components())).into()),
            "OPM" => Ok(Some(i64::from(self.options.overprint_mode)).into()),
            "overprintFlag" => Ok(Value::Boolean(self.options.overprint)),
            "ICCProfileIndirect" => Ok(self.icc_based.icc_profile_indirect().into()),
            "ICCProfileMD5" => Ok(self.icc_based.icc_profile_md5()?.into()),
            "currentTransparencyProfileIndirect" => {
                Ok(current.and_then(PdIccBased::icc_profile_indirect).into())
            }
            "currentTransparencyICCProfileMD5" => match current {
                Some(current) => Ok(current.icc_profile_md5()?.into()),
                None => Ok(Value::Null),
            },
            _ => unknown_property(ICC_BASED_CMYK, name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "iccProfile" => icc_profile_link(&self.icc_based, context),
            _ => unknown_link(ICC_BASED_CMYK, name),
        }
    }
}
