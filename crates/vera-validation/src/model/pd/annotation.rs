// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/pd/{GFPDAnnot, GFPD3DStream}.java,
// impl/pd/annotations

use std::cell::OnceCell;
use std::rc::Rc;

use vera_parser::Error;
use vera_parser::cos::{CosType, Name};

use super::super::common::{key_names, knows_key, link, object_id, optional_link, unknown_link};
use super::super::content_links::{ContentObject, annotation_appearance, color_space_object};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value, cos};
use super::action::{action_object, additional_actions_link};
use super::{destination_link, object_property, structure_parent_lang};
use crate::PdfSpecification;
use crate::pd::annotation::{Pd3dStream, PdAnnotation};
use crate::pd::appearance::PdAppearanceEntry;
use crate::pd::color::{PdColorSpace, color_space};
use crate::pd::resources::PdResourcesHandler;

const STREAM_3D: &str = "PD3DStream";

pub(super) struct Annotation {
    annotation: PdAnnotation,
    object_type: &'static str,
    /// Resources of the page.
    handler: Rc<PdResourcesHandler>,
    appearance: OnceCell<Vec<ContentObject>>,
}

fn object_type(subtype: Option<&Name>) -> &'static str {
    match subtype.map(Name::as_bytes) {
        Some(b"3D") => "PD3DAnnot",
        Some(b"FileAttachment") => "PDFileAttachmentAnnot",
        Some(b"Ink") => "PDInkAnnot",
        Some(b"Link") => "PDLinkAnnot",
        Some(b"Movie") => "PDMovieAnnot",
        Some(b"Popup") => "PDPopupAnnot",
        Some(b"PrinterMark") => "PDPrinterMarkAnnot",
        Some(b"RichMedia") => "PDRichMediaAnnot",
        Some(b"Screen") => "PDScreenAnnot",
        Some(b"Sound") => "PDSoundAnnot",
        Some(b"Stamp") => "PDRubberStampAnnot",
        Some(b"TrapNet") => "PDTrapNetAnnot",
        Some(b"Watermark") => "PDWatermarkAnnot",
        Some(b"Widget") => "PDWidgetAnnot",
        Some(
            b"Caret" | b"Circle" | b"FreeText" | b"Highlight" | b"Line" | b"Polygon" | b"PolyLine"
            | b"Redact" | b"StrikeOut" | b"Square" | b"Squiggly" | b"Text" | b"Underline",
        ) => "PDMarkupAnnot",
        _ => "PDAnnot",
    }
}

impl Annotation {
    pub fn new(annotation: PdAnnotation, handler: Rc<PdResourcesHandler>) -> Self {
        Annotation {
            object_type: object_type(annotation.subtype().as_ref()),
            annotation,
            handler,
            appearance: OnceCell::new(),
        }
    }

    pub fn contains_transparency(&self, context: &mut ValidationContext) -> ModelResult<bool> {
        let appearance = self.appearance(context)?;
        let blend_mode = self.blend_mode(context);
        Ok(appearance.iter().any(|form| form.contains_transparency)
            || blend_mode.is_some_and(|name| name != "Normal"))
    }

    fn appearance(&self, context: &mut ValidationContext) -> ModelResult<&Vec<ContentObject>> {
        if let Some(appearance) = self.appearance.get() {
            return Ok(appearance);
        }
        let entries = [
            self.annotation.normal_appearance(),
            self.annotation.down_appearance(),
            self.annotation.rollover_appearance(),
        ];
        let streams = entries.iter().flatten();
        let forms = streams
            .flat_map(PdAppearanceEntry::appearance_streams)
            .map(|stream| annotation_appearance(stream, &self.handler, context))
            .collect::<ModelResult<_>>()?;
        Ok(self.appearance.get_or_init(|| forms))
    }

    /// Only PDF 2.0 knows blend modes of annotations.
    fn blend_mode(&self, context: &ValidationContext) -> Option<Name> {
        let specification = context.flavour.specification().pdf_specification();
        (specification == PdfSpecification::Iso32000_2_0).then(|| self.annotation.bm().name())?
    }

    /// Looks at the first entry that is there.
    fn contains_appearances(&self) -> bool {
        self.annotation
            .normal_appearance()
            .or_else(|| self.annotation.down_appearance())
            .or_else(|| self.annotation.rollover_appearance())
            .is_some_and(|entry| !entry.appearance_streams().is_empty())
    }

    fn normal_appearance_type(&self) -> Option<&'static str> {
        let entry = self.annotation.normal_appearance()?;
        Some(if entry.is_sub_dictionary() {
            "Dict"
        } else {
            "Stream"
        })
    }

    /// The size along one axis: 0 for the width, 1 for the height.
    fn extent(&self, axis: usize) -> Option<f64> {
        let rect = self.annotation.rect()?;
        Some(rect.get(axis + 2)? - rect.get(axis)?)
    }
}

impl ModelObject<ValidationContext> for Annotation {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn id(&self) -> Option<String> {
        object_id(self.annotation.object(), self.object_type)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        let annotation = &self.annotation;
        Ok(match name {
            "Subtype" => annotation.subtype().map(|name| name.value()).into(),
            "AP" => annotation.cos_ap().and_then(|ap| key_names(&ap)).into(),
            "F" => annotation.f().into(),
            "CA" => annotation.ca().into(),
            "N_type" => self.normal_appearance_type().into(),
            "FT" => annotation.ft()?.map(|name| name.value()).into(),
            "containsC" => annotation.cos_c().is_some().into(),
            "containsIC" => annotation.cos_ic().is_some().into(),
            "width" => self.extent(0).into(),
            "height" => self.extent(1).into(),
            "containsA" => knows_key(annotation.object(), "A").into(),
            "containsAA" => knows_key(annotation.object(), "AA").into(),
            "containsAppearances" => self.contains_appearances().into(),
            _ => return object_property(self.object_type, annotation.object(), name),
        })
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "stream3D" => optional_link(self.annotation.stream_3d().map(|stream| {
                Rc::new(Stream3d {
                    stream,
                    handler: Rc::clone(&self.handler),
                }) as Object
            })),
            "Dest" => destination_link(self.annotation.object()),
            "appearance" => {
                let forms = self.appearance(context)?.iter();
                Ok(forms.map(|form| Some(Rc::clone(&form.object))).collect())
            }
            "A" => optional_link(self.annotation.a().map(action_object)),
            "AA" => additional_actions_link(self.annotation.additional_actions()),
            "Lang" => structure_parent_lang(self.annotation.struct_parent(), context),
            "BM" => optional_link(self.blend_mode(context).as_ref().map(cos::blend_mode)),
            _ => unknown_link(self.object_type, name),
        }
    }
}

struct Stream3d {
    stream: Pd3dStream,
    handler: Rc<PdResourcesHandler>,
}

impl Stream3d {
    fn color_space(&self, context: &mut ValidationContext) -> Result<Option<PdColorSpace>, Error> {
        let object = self.stream.object().key("ColorSpace").unwrap_or_default();
        let name = match object.cos_type() {
            CosType::Name => object.name(),
            CosType::Array => match object.direct_base().as_array().map(|array| array.items()) {
                Some([item]) if item.cos_type() == CosType::Name => item.name(),
                _ => return color_space(Some(&object), None, false, &mut context.caches),
            },
            _ => None,
        };
        match name {
            Some(name) => self.handler.color_space(&name, false, &mut context.caches),
            None => Ok(None),
        }
    }
}

impl ModelObject<ValidationContext> for Stream3d {
    fn object_type(&self) -> &'static str {
        STREAM_3D
    }

    fn id(&self) -> Option<String> {
        object_id(self.stream.object(), STREAM_3D)
    }

    fn property(&self, name: &str, _context: &mut ValidationContext) -> ModelResult<Value> {
        match name {
            "Subtype" => Ok(self.stream.subtype().into()),
            _ => object_property(STREAM_3D, self.stream.object(), name),
        }
    }

    fn linked_objects(&self, name: &str, context: &mut ValidationContext) -> Links {
        match name {
            "colorSpace" => match self.color_space(context)? {
                Some(color_space) => link(color_space_object(&color_space, context)?),
                None => Ok(Vec::new()),
            },
            _ => unknown_link(STREAM_3D, name),
        }
    }
}
