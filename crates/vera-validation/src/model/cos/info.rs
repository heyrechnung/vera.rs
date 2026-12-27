// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model impl/cos/GFCosInfo.java

use std::rc::Rc;

use vera_parser::cos::{CosObject, CosType, parse_date};
use vera_xmp::{XmpDateTime, XmpError, XmpMeta};

use super::super::metadata::{CatalogMetadata, xmp_error};
use super::super::{Links, ModelObject, ModelResult, Object, ValidationContext, Value};
use super::dictionary::{dictionary_links, dictionary_property};

/// `object` is a dictionary itself, no reference to one.
pub(super) fn info(object: &CosObject) -> Object {
    Rc::new(CosInfo(object.clone()))
}

struct CosInfo(CosObject);

type XmpValue<T> = Result<Option<T>, XmpError>;

impl CosInfo {
    fn text(&self, key: &str) -> ModelResult<Value> {
        let value = self.0.key(key).unwrap_or_default();
        match value.cos_type() {
            CosType::Null => Ok(Value::Null),
            CosType::String => {
                let text = value.string().unwrap_or_default();
                Ok(text.strip_suffix('\0').unwrap_or(&text).into())
            }
            _ => super::super::common::printed(&value),
        }
    }

    /// `null` if the date is missing.
    fn dates_match(&self, key: &str, xmp_date: Option<XmpDateTime>) -> Value {
        let Some(date) = self.0.string_key(key) else {
            return Value::Null;
        };
        let xmp_date = xmp_date.map(|date| date.to_epoch_millis(0));
        (xmp_date.is_some() && xmp_date == parse_date(&date)).into()
    }
}

/// `null` without metadata and for a value that cannot be read.
fn xmp_value<T>(
    context: &mut ValidationContext,
    read: impl FnOnce(&XmpMeta) -> XmpValue<T>,
) -> ModelResult<Option<T>> {
    let CatalogMetadata::Read(metadata) = context.metadata.catalog(&context.pd_document)? else {
        return Ok(None);
    };
    match read(&metadata) {
        Ok(value) => Ok(value),
        Err(error) => Ok(xmp_error(error)?),
    }
}

fn owned(value: XmpValue<&str>) -> XmpValue<String> {
    Ok(value?.map(str::to_owned))
}

fn creator(metadata: &XmpMeta) -> XmpValue<String> {
    Ok(metadata.creator()?.map(|names| match names.as_slice() {
        [name] => (*name).to_owned(),
        names => format!("[{}]", names.join(",")),
    }))
}

fn creator_count(metadata: &XmpMeta) -> XmpValue<i64> {
    Ok(metadata.creator()?.map(|names| names.len() as i64))
}

impl ModelObject<ValidationContext> for CosInfo {
    fn object_type(&self) -> &'static str {
        "CosInfo"
    }

    fn property(&self, name: &str, context: &mut ValidationContext) -> ModelResult<Value> {
        Ok(match name {
            "ModDate" | "CreationDate" => self.0.string_key(name).into(),
            "Title" | "Author" | "Subject" | "Producer" | "Creator" | "Keywords" => {
                return self.text(name);
            }
            "XMPTitle" => xmp_value(context, |xmp| owned(xmp.title()))?.into(),
            "XMPCreator" => xmp_value(context, creator)?.into(),
            "XMPCreatorSize" => xmp_value(context, creator_count)?.into(),
            "XMPProducer" => xmp_value(context, |xmp| owned(xmp.producer()))?.into(),
            "XMPCreatorTool" => xmp_value(context, |xmp| owned(xmp.creator_tool()))?.into(),
            "XMPKeywords" => xmp_value(context, |xmp| owned(xmp.keywords()))?.into(),
            "XMPDescription" => xmp_value(context, |xmp| owned(xmp.description()))?.into(),
            "XMPCreateDate" => format_date(xmp_value(context, XmpMeta::create_date)?),
            "XMPModifyDate" => format_date(xmp_value(context, XmpMeta::modify_date)?),
            "doCreationDatesMatch" => {
                self.dates_match("CreationDate", xmp_value(context, XmpMeta::create_date)?)
            }
            "doModDatesMatch" => {
                self.dates_match("ModDate", xmp_value(context, XmpMeta::modify_date)?)
            }
            _ => return dictionary_property("CosInfo", &self.0, name),
        })
    }

    fn linked_objects(&self, name: &str, _context: &mut ValidationContext) -> Links {
        dictionary_links("CosInfo", &self.0, name)
    }
}

/// `DateConverter.toXMPDateFormat`: in UTC, which is the time zone the
/// original uses for a value without one.
fn format_date(date: Option<XmpDateTime>) -> Value {
    date.map(|date| format_utc(date.to_epoch_millis(0))).into()
}

fn format_utc(millis: i64) -> String {
    let days = millis.div_euclid(86_400_000);
    let time = millis.rem_euclid(86_400_000);
    // days of the proleptic Gregorian calendar, counted in eras of 400 years from March 1
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        time / 3_600_000,
        time / 60_000 % 60,
        time / 1000 % 60,
        time % 1000
    )
}

#[cfg(test)]
mod tests {
    use super::format_utc;

    #[test]
    fn formats_dates_in_utc() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(format_utc(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(format_utc(-1), "1969-12-31T23:59:59.999Z");
        assert_eq!(format_utc(1_798_336_115_042), "2026-12-27T01:48:35.042Z");
    }
}
