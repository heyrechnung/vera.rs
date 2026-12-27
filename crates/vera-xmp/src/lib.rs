// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! XMP reader, ported from xmp-core in veraPDF-library v1.30.4.
//!
//! It reads packets the way veraPDF does, without normalization: aliases stay where they are
//! and Dublin Core properties keep the form they have in the packet.

mod byte_buffer;
pub mod consts;
mod date_time;
mod error;
mod fix_ascii_controls;
mod latin1_converter;
mod limits;
mod meta_parser;
mod namespace_registry;
mod parse_rdf;
mod property_options;
mod utils;
mod xml;
mod xmp_meta;
mod xmp_node;

pub use date_time::XmpDateTime;
pub use error::{XmpError, XmpErrorCode};
pub use limits::XmpLimits;
pub use namespace_registry::NamespaceRegistry;
pub use property_options::PropertyOptions;
pub use xmp_meta::{XmpMeta, XmpNode};
pub use xmp_node::XmpNodeId;
