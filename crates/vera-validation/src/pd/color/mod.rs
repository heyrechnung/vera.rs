// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/colors/*.java

mod factory;
mod icc_based;

pub(super) use factory::from_jpx;
pub use factory::{color_space, default_color_space_name};
pub use icc_based::{IccProfileStream, PdIccBased};

use vera_parser::Result;
use vera_parser::cos::{CosObject, CosType, Name};

use super::function::PdFunction;
use super::pattern::PdPattern;
use super::resources::{PdCaches, PdResources};

/// Identity of a color space object in Java. Two color spaces read from the
/// same PDF object can have different IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ColorSpaceId(pub(super) u64);

/// `PDColorSpace`. `isInherited` is not ported, no PDF/A rule reads it.
#[derive(Debug, Clone)]
pub struct PdColorSpace {
    id: ColorSpaceId,
    kind: PdColorSpaceKind,
}

#[derive(Debug, Clone)]
pub enum PdColorSpaceKind {
    DeviceGray,
    DeviceRgb,
    DeviceCmyk,
    CalGray(CosObject),
    CalRgb(CosObject),
    Lab(CosObject),
    IccBased(PdIccBased),
    Indexed(PdIndexed),
    Separation(PdSeparation),
    DeviceN(PdDeviceN),
    Pattern(PdPattern),
}

impl PdColorSpace {
    /// First ID that is not taken by one of the shared instances below.
    pub(super) const FIRST_FREE_ID: u64 = 4;

    /// `PDDeviceGray.INSTANCE`
    pub fn device_gray() -> Self {
        Self::shared(0, PdColorSpaceKind::DeviceGray)
    }

    /// `PDDeviceRGB.INSTANCE`
    pub fn device_rgb() -> Self {
        Self::shared(1, PdColorSpaceKind::DeviceRgb)
    }

    /// `PDDeviceCMYK.INSTANCE`
    pub fn device_cmyk() -> Self {
        Self::shared(2, PdColorSpaceKind::DeviceCmyk)
    }

    /// `PDPattern.INSTANCE`
    pub fn pattern() -> Self {
        Self::shared(
            3,
            PdColorSpaceKind::Pattern(PdPattern::Unspecified { underlying: None }),
        )
    }

    fn shared(id: u64, kind: PdColorSpaceKind) -> Self {
        PdColorSpace {
            id: ColorSpaceId(id),
            kind,
        }
    }

    pub(super) fn new(kind: PdColorSpaceKind, caches: &mut PdCaches) -> Self {
        Self::shared(caches.next_id(), kind)
    }

    pub fn id(&self) -> ColorSpaceId {
        self.id
    }

    pub fn kind(&self) -> &PdColorSpaceKind {
        &self.kind
    }

    pub fn object(&self) -> CosObject {
        match &self.kind {
            PdColorSpaceKind::DeviceGray
            | PdColorSpaceKind::DeviceRgb
            | PdColorSpaceKind::DeviceCmyk => Name::from(self.type_name()).into(),
            PdColorSpaceKind::CalGray(object)
            | PdColorSpaceKind::CalRgb(object)
            | PdColorSpaceKind::Lab(object) => object.clone(),
            PdColorSpaceKind::IccBased(icc_based) => icc_based.object().clone(),
            PdColorSpaceKind::Indexed(indexed) => indexed.0.object.clone(),
            PdColorSpaceKind::Separation(separation) => separation.0.object.clone(),
            PdColorSpaceKind::DeviceN(device_n) => device_n.0.object.clone(),
            PdColorSpaceKind::Pattern(pattern) => pattern.object(),
        }
    }

    /// `getType()`
    pub fn type_name(&self) -> &'static str {
        match self.kind {
            PdColorSpaceKind::DeviceGray => "DeviceGray",
            PdColorSpaceKind::DeviceRgb => "DeviceRGB",
            PdColorSpaceKind::DeviceCmyk => "DeviceCMYK",
            PdColorSpaceKind::CalGray(_) => "CalGray",
            PdColorSpaceKind::CalRgb(_) => "CalRGB",
            PdColorSpaceKind::Lab(_) => "Lab",
            PdColorSpaceKind::IccBased(_) => "ICCBased",
            PdColorSpaceKind::Indexed(_) => "Indexed",
            PdColorSpaceKind::Separation(_) => "Separation",
            PdColorSpaceKind::DeviceN(_) => "DeviceN",
            PdColorSpaceKind::Pattern(_) => "Pattern",
        }
    }

    /// -1 if unknown.
    pub fn number_of_components(&self) -> i32 {
        match &self.kind {
            PdColorSpaceKind::DeviceGray
            | PdColorSpaceKind::CalGray(_)
            | PdColorSpaceKind::Indexed(_)
            | PdColorSpaceKind::Separation(_) => 1,
            PdColorSpaceKind::DeviceRgb
            | PdColorSpaceKind::CalRgb(_)
            | PdColorSpaceKind::Lab(_) => 3,
            PdColorSpaceKind::DeviceCmyk => 4,
            PdColorSpaceKind::IccBased(icc_based) => icc_based.number_of_components(),
            PdColorSpaceKind::DeviceN(device_n) => {
                i32::try_from(device_n.names().len()).unwrap_or(i32::MAX)
            }
            PdColorSpaceKind::Pattern(_) => -1,
        }
    }
}

/// `PDSpecialColorSpace`: a color space array that refers to another color
/// space, which is resolved anew on every access.
#[derive(Debug, Clone)]
struct SpecialColorSpace {
    object: CosObject,
    resources: Option<PdResources>,
    was_default: bool,
}

impl SpecialColorSpace {
    fn at(&self, index: usize) -> CosObject {
        self.object.at(index).unwrap_or_default()
    }

    fn base(&self, index: usize, caches: &mut PdCaches) -> Result<Option<PdColorSpace>> {
        color_space(
            Some(&self.at(index)),
            self.resources.as_ref(),
            self.was_default,
            caches,
        )
    }
}

#[derive(Debug, Clone)]
pub struct PdIndexed(SpecialColorSpace);

impl PdIndexed {
    pub fn base(&self, caches: &mut PdCaches) -> Result<Option<PdColorSpace>> {
        self.0.base(1, caches)
    }
}

#[derive(Debug, Clone)]
pub struct PdSeparation(SpecialColorSpace);

impl PdSeparation {
    pub fn colorant_name(&self) -> CosObject {
        self.0.at(1)
    }

    pub fn alternate(&self, caches: &mut PdCaches) -> Result<Option<PdColorSpace>> {
        self.0.base(2, caches)
    }

    pub fn cos_tint_transform(&self) -> CosObject {
        self.0.at(3)
    }

    pub fn tint_transform(&self) -> Result<Option<PdFunction>> {
        PdFunction::create(Some(&self.cos_tint_transform()))
    }
}

#[derive(Debug, Clone)]
pub struct PdDeviceN(SpecialColorSpace);

impl PdDeviceN {
    /// Every item of the array counts, names or not.
    pub fn names(&self) -> Vec<CosObject> {
        let names = self.0.at(1).direct_base();
        names
            .as_array()
            .map_or_else(Vec::new, |array| array.items().to_vec())
    }

    pub fn alternate_space(&self, caches: &mut PdCaches) -> Result<Option<PdColorSpace>> {
        self.0.base(2, caches)
    }

    pub fn cos_tint_transform(&self) -> CosObject {
        self.0.at(3)
    }

    pub fn tint_transform(&self) -> Result<Option<PdFunction>> {
        PdFunction::create(Some(&self.cos_tint_transform()))
    }

    pub fn attributes(&self) -> CosObject {
        self.0.at(4)
    }

    fn attribute_dictionary(&self, key: &str) -> Option<CosObject> {
        let attributes = Some(self.attributes()).filter(is_dictionary)?;
        attributes.key(key).filter(is_dictionary)
    }

    /// `None` for each entry that is not a color space.
    pub fn colorants(&self, caches: &mut PdCaches) -> Result<Vec<Option<PdColorSpace>>> {
        let colorants = self.attribute_dictionary("Colorants");
        colorants
            .and_then(|colorants| colorants.values())
            .unwrap_or_default()
            .iter()
            .map(|value| color_space(Some(value), self.0.resources.as_ref(), false, caches))
            .collect()
    }

    pub fn process_color_space(&self, caches: &mut PdCaches) -> Result<Option<PdColorSpace>> {
        let Some(process) = self.attribute_dictionary("Process") else {
            return Ok(None);
        };
        color_space(
            process.key("ColorSpace").as_ref(),
            self.0.resources.as_ref(),
            self.0.was_default,
            caches,
        )
    }
}

fn is_dictionary(object: &CosObject) -> bool {
    object.cos_type() == CosType::Dictionary
}
