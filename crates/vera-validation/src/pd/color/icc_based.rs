// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/colors/PDICCBased.java,
// external/ICCProfile.java

use std::sync::{Arc, OnceLock};

use vera_parser::cos::{CosKey, CosObject, CosStream, CosType, FilterFlags};
use vera_parser::source::SourceKind;
use vera_parser::stream::ByteStream;
use vera_parser::{Error, Result};

use super::{PdColorSpace, color_space};
use crate::external::{IccProfile, StreamKind};
use crate::pd::resources::PdCaches;

/// `ICCProfile` with the stream it was read from.
#[derive(Debug, Clone)]
pub struct IccProfileStream {
    object: CosObject,
    profile: Arc<IccProfile>,
    md5: Arc<OnceLock<Result<Option<String>>>>,
}

impl IccProfileStream {
    /// Prefer [`PdCaches::icc_profile`], which decodes a shared profile once.
    pub fn new(object: &CosObject) -> Result<Self> {
        let kind = stream_kind(object);
        Ok(IccProfileStream {
            object: object.clone(),
            profile: Arc::new(IccProfile::new(&mut *decoded_data(object)?, kind)?),
            md5: Arc::default(),
        })
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn profile(&self) -> &IccProfile {
        &self.profile
    }

    /// `N` of the stream dictionary, the profile itself is not consulted.
    pub fn number_of_colorants(&self) -> Option<i64> {
        self.object.integer_key("N")
    }

    /// One char per byte.
    pub fn md5(&self) -> Result<Option<String>> {
        let compute = || self.profile.md5(|| decoded_data(&self.object));
        self.md5.get_or_init(compute).clone()
    }

    pub fn alternate(&self, caches: &mut PdCaches) -> Result<Option<PdColorSpace>> {
        color_space(self.object.key("Alternate").as_ref(), None, false, caches)
    }
}

fn decoded_data(object: &CosObject) -> Result<Box<dyn ByteStream>> {
    object
        .data(FilterFlags::Decode)?
        .ok_or_else(|| Error::runtime("NullPointerException: ICC profile is not a stream"))
}

/// Unknown filters pass a call through to the stream below.
fn stream_kind(object: &CosObject) -> StreamKind {
    let direct = object.direct_base();
    let Some(stream) = direct.as_stream() else {
        return StreamKind::Memory;
    };
    let is_filtered = stream.filters().names().iter().flatten().any(|name| {
        matches!(
            name.as_bytes(),
            b"ASCIIHexDecode"
                | b"ASCII85Decode"
                | b"RunLengthDecode"
                | b"FlateDecode"
                | b"LZWDecode"
        )
    });
    if is_filtered || is_encrypted(stream) {
        return StreamKind::Filtered;
    }
    match stream.source().kind() {
        SourceKind::File => StreamKind::File,
        SourceKind::Memory => StreamKind::Memory,
    }
}

/// Without encryption `raw_source` shares the bytes of the file.
fn is_encrypted(stream: &CosStream) -> bool {
    stream.raw_source().map_or(true, |raw| {
        !std::ptr::eq(raw.as_slice(), stream.source().as_slice())
    })
}

#[derive(Debug, Clone)]
pub struct PdIccBased {
    object: CosObject,
    profile: Option<IccProfileStream>,
    number_of_components: i32,
}

impl PdIccBased {
    pub(super) fn new(object: &CosObject, caches: &mut PdCaches) -> Result<Self> {
        let stream = object
            .at(1)
            .filter(|stream| stream.cos_type() == CosType::Stream);
        let profile = stream
            .map(|stream| caches.icc_profile(&stream))
            .transpose()?;
        Ok(Self::with_profile(object.clone(), profile))
    }

    /// For a profile embedded in a JPEG 2000 image.
    pub(super) fn from_stream(stream: CosObject) -> Result<Self> {
        let profile = IccProfileStream::new(&stream)?;
        Ok(Self::with_profile(stream, Some(profile)))
    }

    pub(super) fn without_profile(number_of_components: i32) -> Self {
        PdIccBased {
            object: CosObject::empty(),
            profile: None,
            number_of_components,
        }
    }

    fn with_profile(object: CosObject, profile: Option<IccProfileStream>) -> Self {
        let colorants = profile
            .as_ref()
            .and_then(IccProfileStream::number_of_colorants);
        PdIccBased {
            object,
            profile,
            number_of_components: colorants.map_or(-1, |colorants| colorants as i32),
        }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    /// `getICCProfile()`
    pub fn icc_profile(&self) -> Option<&IccProfileStream> {
        self.profile.as_ref()
    }

    pub fn number_of_components(&self) -> i32 {
        self.number_of_components
    }

    /// `getColorSpaceType()`: the signature in the profile header.
    pub fn color_space_type(&self) -> Option<String> {
        self.profile.as_ref()?.profile().color_space()
    }

    /// `getICCProfileIndirect()`: only for a profile given as a reference.
    pub fn icc_profile_indirect(&self) -> Option<String> {
        let CosKey { number, generation } = self.profile.as_ref()?.object().reference_key()?;
        Some(format!("{number} {generation}"))
    }

    /// `getICCProfileMD5()`
    pub fn icc_profile_md5(&self) -> Result<Option<String>> {
        self.profile
            .as_ref()
            .map_or(Ok(None), IccProfileStream::md5)
    }

    pub fn alternate(&self, caches: &mut PdCaches) -> Result<Option<PdColorSpace>> {
        let Some(profile) = &self.profile else {
            return Ok(None);
        };
        let alternate = profile.alternate(caches)?;
        Ok(alternate.or_else(|| match self.number_of_components {
            1 => Some(PdColorSpace::device_gray()),
            3 => Some(PdColorSpace::device_rgb()),
            4 => Some(PdColorSpace::device_cmyk()),
            _ => None,
        }))
    }
}
