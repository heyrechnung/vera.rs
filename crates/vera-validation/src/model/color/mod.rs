// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! Color spaces, patterns, functions and the other resources that describe
//! how something is painted.

mod color_space;
mod device_n;
mod ext_g_state;
mod function;
mod group;
mod halftone;
mod icc_profile;
mod pattern;
mod resources;
mod separation;
mod transparency_color_space;

pub(crate) use color_space::{
    ColorSpace, PaintOptions, color_space_object, is_known_color_space, optional_color_space,
    painted_color_space,
};
pub(crate) use ext_g_state::ext_g_state_object;
pub(crate) use group::group_object;
pub(crate) use icc_profile::icc_output_profile;
pub(crate) use pattern::{TilingPattern, shading_object};
pub(crate) use resources::resources_object;
pub(crate) use transparency_color_space::transparency_color_space_object;
