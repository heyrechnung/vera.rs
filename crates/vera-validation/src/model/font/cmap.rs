// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model
// GFPDCmap.java, GFPDReferencedCMap.java, GFCMapFile.java

use std::rc::Rc;

use super::{
    FontContext, Links, ModelObject, ModelRef, ModelResult, Value, text_value, unknown_link,
    unknown_property,
};
use crate::pd::font::{CMapFile, PdCMap};

const FILE_TYPE: &str = "CMapFile";

pub(super) struct CMapObject {
    cmap: PdCMap,
    object_type: &'static str,
}

impl CMapObject {
    /// The `Encoding` of a Type 0 font.
    pub fn new(cmap: &PdCMap) -> Self {
        CMapObject {
            cmap: PdCMap::new(cmap.object().clone()),
            object_type: "PDCMap",
        }
    }
}

impl<C: FontContext> ModelObject<C> for CMapObject {
    fn object_type(&self) -> &'static str {
        self.object_type
    }

    fn id(&self) -> Option<String> {
        let key = self.cmap.object().object_key()?;
        Some(format!(
            "{} {} obj {}",
            key.number, key.generation, self.object_type
        ))
    }

    fn property(&self, name: &str, _: &mut C) -> ModelResult<Value> {
        match name {
            "CMapName" => Ok(text_value(self.cmap.name())),
            "containsEmbeddedFile" => Ok(Value::Boolean(self.cmap.is_embedded())),
            _ => unknown_property(self.object_type, name),
        }
    }

    fn linked_objects(&self, link: &str, _: &mut C) -> Links<C> {
        let object: Option<ModelRef<C>> = match link {
            "UseCMap" => self.cmap.used_cmap().map(|cmap| {
                Rc::new(CMapObject {
                    cmap,
                    object_type: "PDReferencedCMap",
                }) as ModelRef<C>
            }),
            "embeddedFile" => {
                let file = self.cmap.embedded_file();
                file.map(|file| Rc::new(CMapFileObject(file)) as ModelRef<C>)
            }
            _ => return unknown_link(self.object_type, link),
        };
        Ok(object.map(Some).into_iter().collect())
    }
}

struct CMapFileObject(CMapFile);

impl<C: FontContext> ModelObject<C> for CMapFileObject {
    fn object_type(&self) -> &'static str {
        FILE_TYPE
    }

    fn property(&self, name: &str, context: &mut C) -> ModelResult<Value> {
        let caches = &mut context.fonts().caches;
        let value = match name {
            "WMode" => self.0.w_mode(caches)?,
            "dictWMode" => self.0.dictionary_w_mode(),
            "maximalCID" => self.0.max_cid(caches)?,
            _ => return unknown_property(FILE_TYPE, name),
        };
        Ok(Value::Integer(value.into()))
    }

    fn linked_objects(&self, link: &str, _: &mut C) -> Links<C> {
        unknown_link(FILE_TYPE, link)
    }
}
