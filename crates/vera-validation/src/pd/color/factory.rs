// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/factory/colors/ColorSpaceFactory.java

use std::sync::Arc;

use vera_parser::Result;
use vera_parser::cos::{CosDictionary, CosObject, CosStream, CosType, FilterFlags, Name};
use vera_parser::source::{ByteSource, SourceKind};

use super::{
    PdColorSpace, PdColorSpaceKind, PdDeviceN, PdIccBased, PdIndexed, PdSeparation,
    SpecialColorSpace,
};
use crate::external::JpxColorSpace;
use crate::pd::pattern::{PdPattern, PdShadingPattern, PdTilingPattern};
use crate::pd::resources::{PdCaches, PdResources};

/// `getDefaultValue`: the name of the default color space that replaces a
/// device color space.
pub fn default_color_space_name(
    resources: Option<&PdResources>,
    name: &Name,
) -> Option<&'static str> {
    let default_name = match name.as_bytes() {
        b"DeviceCMYK" => "DefaultCMYK",
        b"DeviceRGB" => "DefaultRGB",
        b"DeviceGray" => "DefaultGray",
        _ => return None,
    };
    resources?
        .has_color_space(default_name)
        .then_some(default_name)
}

/// `getColorSpace`. A dictionary or stream is always read as a pattern.
/// `was_default` is true while a default color space is resolved, it keeps a
/// device color space in there from being replaced again.
pub fn color_space(
    base: Option<&CosObject>,
    resources: Option<&PdResources>,
    was_default: bool,
    caches: &mut PdCaches,
) -> Result<Option<PdColorSpace>> {
    let Some(base) = base else {
        return Ok(None);
    };
    // Java has no cycle check and overflows its stack
    caches.nested(|caches| match base.cos_type() {
        CosType::Name => match base.name() {
            Some(name) => from_name(&name, resources, was_default, caches),
            None => Ok(None),
        },
        CosType::Array => from_array(base, resources, was_default, caches),
        CosType::Dictionary | CosType::Stream => Ok(pattern(base, resources, caches)),
        _ => Ok(None),
    })
}

fn from_name(
    name: &Name,
    resources: Option<&PdResources>,
    was_default: bool,
    caches: &mut PdCaches,
) -> Result<Option<PdColorSpace>> {
    if !was_default
        && let Some(resources) = resources
        && let Some(default_name) = default_color_space_name(Some(resources), name)
    {
        return resources.color_space(&default_name.into(), true, caches);
    }
    Ok(Some(match name.as_bytes() {
        b"DeviceGray" => PdColorSpace::device_gray(),
        b"DeviceRGB" => PdColorSpace::device_rgb(),
        b"DeviceCMYK" => PdColorSpace::device_cmyk(),
        b"Pattern" => PdColorSpace::pattern(),
        _ => {
            return match resources {
                Some(resources) if resources.has_color_space(name) => {
                    resources.color_space(name, false, caches)
                }
                _ => Ok(None),
            };
        }
    }))
}

fn from_array(
    base: &CosObject,
    resources: Option<&PdResources>,
    was_default: bool,
    caches: &mut PdCaches,
) -> Result<Option<PdColorSpace>> {
    let direct = base.direct_base();
    let items = direct.as_array().map_or(&[][..], |array| array.items());
    let (first, second) = match items {
        [] => return Ok(None),
        [only] => return color_space(Some(only), resources, was_default, caches),
        [first, second, ..] => (first, second),
    };
    let Some(name) = first.name() else {
        return Ok(None);
    };
    let special = |was_default| SpecialColorSpace {
        object: base.clone(),
        resources: resources.cloned(),
        was_default,
    };
    let kind = match name.as_bytes() {
        b"CalGray" => PdColorSpaceKind::CalGray(base.clone()),
        b"CalRGB" => PdColorSpaceKind::CalRgb(base.clone()),
        b"Lab" => PdColorSpaceKind::Lab(base.clone()),
        b"ICCBased" => PdColorSpaceKind::IccBased(PdIccBased::new(base, caches)?),
        b"Separation" => PdColorSpaceKind::Separation(PdSeparation(special(was_default))),
        b"DeviceN" => PdColorSpaceKind::DeviceN(PdDeviceN(special(was_default))),
        b"Indexed" => PdColorSpaceKind::Indexed(PdIndexed(special(false))),
        b"Pattern" => return pattern_with_underlying(second, resources, caches).map(Some),
        b"CalCMYK" => return from_name(&"DeviceCMYK".into(), resources, was_default, caches),
        _ => return Ok(None),
    };
    Ok(Some(PdColorSpace::new(kind, caches)))
}

/// `PDPattern.createPattern`
fn pattern_with_underlying(
    underlying: &CosObject,
    resources: Option<&PdResources>,
    caches: &mut PdCaches,
) -> Result<PdColorSpace> {
    if underlying.is_empty() {
        return Ok(PdColorSpace::pattern());
    }
    let underlying = color_space(Some(underlying), resources, false, caches)?.map(Arc::new);
    let kind = PdColorSpaceKind::Pattern(PdPattern::Unspecified { underlying });
    Ok(PdColorSpace::new(kind, caches))
}

fn pattern(
    base: &CosObject,
    resources: Option<&PdResources>,
    caches: &mut PdCaches,
) -> Option<PdColorSpace> {
    let pattern = match base.integer_key("PatternType")? as i32 {
        1 => PdPattern::Tiling(PdTilingPattern::new(base.clone())),
        2 => PdPattern::Shading(PdShadingPattern::new(base.clone(), resources.cloned())),
        _ => return None,
    };
    Some(PdColorSpace::new(
        PdColorSpaceKind::Pattern(pattern),
        caches,
    ))
}

/// The color space that `JPEG2000` creates for an image.
pub(in crate::pd) fn from_jpx(
    color_space: &JpxColorSpace,
    caches: &mut PdCaches,
) -> Result<PdColorSpace> {
    let kind = match color_space {
        JpxColorSpace::DeviceCmyk => return Ok(PdColorSpace::device_cmyk()),
        JpxColorSpace::Lab => PdColorSpaceKind::Lab(CosDictionary::new().into()),
        JpxColorSpace::IccBased {
            number_of_components,
            profile,
        } => {
            let stream = profile.as_deref().map(|profile| {
                let mut dictionary = CosDictionary::new();
                dictionary.set_integer_key("N", i64::from(*number_of_components));
                let source = ByteSource::new(profile.into(), SourceKind::Memory);
                CosStream::new(dictionary, source, FilterFlags::RawData).into()
            });
            PdColorSpaceKind::IccBased(match stream {
                Some(stream) => PdIccBased::from_stream(stream)?,
                None => PdIccBased::without_profile(*number_of_components),
            })
        }
    };
    Ok(PdColorSpace::new(kind, caches))
}
