// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/pd/font/PDFontDescriptor.java

use vera_parser::cos::{CosDictionary, CosObject, CosType, Name};

const SYMBOLIC: i32 = 1 << 2;

#[derive(Debug)]
pub struct PdFontDescriptor {
    object: CosObject,
    is_symbolic: bool,
}

impl PdFontDescriptor {
    /// `object` is the value of `FontDescriptor`. Anything but a dictionary
    /// counts as an empty one.
    pub fn new(object: CosObject) -> Self {
        let object = match object.cos_type() {
            CosType::Dictionary => object,
            _ => CosDictionary::new().into(),
        };
        let flags = object.integer_key("Flags").unwrap_or_default() as i32;
        PdFontDescriptor {
            is_symbolic: flags & SYMBOLIC != 0,
            object,
        }
    }

    /// `getDescriptorFromMetrics`: replaces an empty descriptor of a standard
    /// font.
    pub fn for_standard_font(is_symbolic: bool) -> Self {
        PdFontDescriptor {
            object: CosDictionary::new().into(),
            is_symbolic,
        }
    }

    pub fn object(&self) -> &CosObject {
        &self.object
    }

    pub fn is_symbolic(&self) -> bool {
        self.is_symbolic
    }

    /// `None` if the key is missing, 0 if it is not a number.
    pub fn missing_width(&self) -> Option<f64> {
        self.object
            .known_key("MissingWidth")?
            .then(|| self.object.real_key("MissingWidth").unwrap_or_default())
    }

    pub fn char_set(&self) -> Option<String> {
        self.object.string_key("CharSet")
    }

    /// The stream under `FontFile`, `FontFile2` or `FontFile3`.
    pub fn font_file(&self, key: &str) -> Option<CosObject> {
        self.stream(key)
    }

    pub fn cid_set(&self) -> Option<CosObject> {
        self.stream("CIDSet")
    }

    fn stream(&self, key: &str) -> Option<CosObject> {
        let stream = self.object.key(key)?;
        (stream.cos_type() == CosType::Stream).then(|| stream.direct_base())
    }

    /// `PDFont.getProgramSubtype`: `Subtype` of the first font file there is.
    pub fn font_file_subtype(&self) -> Option<Name> {
        ["FontFile", "FontFile2", "FontFile3"]
            .into_iter()
            .find_map(|key| self.font_file(key))?
            .name_key("Subtype")
    }
}
