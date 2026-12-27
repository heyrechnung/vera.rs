// =================================================================================================
// ADOBE SYSTEMS INCORPORATED
// Copyright 2006 Adobe Systems Incorporated
// All Rights Reserved
//
// NOTICE:  Adobe permits you to use, modify, and distribute this file in accordance with the terms
// of the Adobe license agreement accompanying it.
// =================================================================================================
//
// The license agreement is in the file LICENSE-ADOBE of this crate.
// Ported from veraPDF-library v1.30.4:
// xmp-core/src/main/java/org/verapdf/xmp/options/PropertyOptions.java,
// xmp-core/src/main/java/org/verapdf/xmp/options/Options.java

use crate::error::{XmpError, XmpErrorCode};

const URI: u32 = 0x0000_0002;
const HAS_QUALIFIERS: u32 = 0x0000_0010;
const QUALIFIER: u32 = 0x0000_0020;
const HAS_LANGUAGE: u32 = 0x0000_0040;
const HAS_TYPE: u32 = 0x0000_0080;
const STRUCT: u32 = 0x0000_0100;
const ARRAY: u32 = 0x0000_0200;
const ARRAY_ORDERED: u32 = 0x0000_0400;
const ARRAY_ALTERNATE: u32 = 0x0000_0800;
const ARRAY_ALT_TEXT: u32 = 0x0000_1000;

/// The form of a property.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct PropertyOptions(u32);

impl PropertyOptions {
    fn get(self, option: u32) -> bool {
        self.0 & option != 0
    }

    fn set(&mut self, option: u32, value: bool) {
        if value {
            self.0 |= option;
        } else {
            self.0 &= !option;
        }
    }

    /// The bits as in the original.
    pub fn bits(self) -> u32 {
        self.0
    }

    pub fn is_uri(self) -> bool {
        self.get(URI)
    }

    pub fn has_qualifiers(self) -> bool {
        self.get(HAS_QUALIFIERS)
    }

    pub fn is_qualifier(self) -> bool {
        self.get(QUALIFIER)
    }

    pub fn has_language(self) -> bool {
        self.get(HAS_LANGUAGE)
    }

    pub fn has_type(self) -> bool {
        self.get(HAS_TYPE)
    }

    pub fn is_struct(self) -> bool {
        self.get(STRUCT)
    }

    pub fn is_array(self) -> bool {
        self.get(ARRAY)
    }

    /// True for rdf:Seq and rdf:Alt.
    pub fn is_array_ordered(self) -> bool {
        self.get(ARRAY_ORDERED)
    }

    pub fn is_array_alternate(self) -> bool {
        self.get(ARRAY_ALTERNATE)
    }

    pub fn is_array_alt_text(self) -> bool {
        self.get(ARRAY_ALT_TEXT)
    }

    /// Neither a struct nor an array.
    pub fn is_simple(self) -> bool {
        !self.get(ARRAY | STRUCT)
    }

    pub(crate) fn set_uri(&mut self, value: bool) {
        self.set(URI, value);
    }

    pub(crate) fn set_has_qualifiers(&mut self, value: bool) {
        self.set(HAS_QUALIFIERS, value);
    }

    pub(crate) fn set_qualifier(&mut self, value: bool) {
        self.set(QUALIFIER, value);
    }

    pub(crate) fn set_has_language(&mut self, value: bool) {
        self.set(HAS_LANGUAGE, value);
    }

    pub(crate) fn set_has_type(&mut self, value: bool) {
        self.set(HAS_TYPE, value);
    }

    pub(crate) fn set_struct(&mut self, value: bool) {
        self.set(STRUCT, value);
    }

    pub(crate) fn set_array(&mut self, value: bool) {
        self.set(ARRAY, value);
    }

    pub(crate) fn set_array_ordered(&mut self, value: bool) {
        self.set(ARRAY_ORDERED, value);
    }

    pub(crate) fn set_array_alternate(&mut self, value: bool) {
        self.set(ARRAY_ALTERNATE, value);
    }

    pub(crate) fn set_array_alt_text(&mut self, value: bool) {
        self.set(ARRAY_ALT_TEXT, value);
    }

    pub(crate) fn merge_with(&mut self, other: PropertyOptions) -> Result<(), XmpError> {
        let merged = PropertyOptions(self.0 | other.0);
        if merged.is_struct() && merged.is_array() {
            return Err(XmpError::new(
                XmpErrorCode::BadOptions,
                "IsStruct and IsArray options are mutually exclusive",
            ));
        }
        if merged.is_uri() && !merged.is_simple() {
            return Err(XmpError::new(
                XmpErrorCode::BadOptions,
                "Structs and arrays can't have \"value\" options",
            ));
        }
        *self = merged;
        Ok(())
    }
}
