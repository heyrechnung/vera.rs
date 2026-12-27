// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/pdfa/parsers/pkcs7/X509CertificateImpl.java

use super::der::{
    DerInputStream, DerValue, DerValues, TAG_GENERALIZED_TIME, TAG_NULL, TAG_SEQUENCE, TAG_SET,
    TAG_UTC_TIME, encode,
};
use super::{DerError, DerResult};

/// The checks of the `X509CertificateImpl` constructor. One bad certificate
/// makes the whole PKCS#7 data unreadable.
pub(super) fn check_certificate(mut value: DerValue) -> DerResult<()> {
    if value.tag != TAG_SEQUENCE {
        return Err(DerError::Io);
    }
    let mut info = value.input.value()?;
    let mut algorithm = value.input.value()?;
    let signature = value.input.value()?;
    require(value.input.available() == 0)?;
    let algorithm = parse_algorithm_id(&mut algorithm)?;
    signature.check_bit_string()?;
    require(info.tag == TAG_SEQUENCE)?;
    check_certificate_info(&mut info.input, &algorithm)
}

fn require(condition: bool) -> DerResult<()> {
    if condition { Ok(()) } else { Err(DerError::Io) }
}

fn parse_algorithm_id(value: &mut DerValue) -> DerResult<Vec<u8>> {
    require(value.tag == TAG_SEQUENCE)?;
    let id = value.input.oid()?;
    if value.input.available() != 0 {
        let parameters = value.input.value()?;
        require(parameters.tag != TAG_NULL || parameters.length == 0)?;
    }
    require(value.input.available() == 0)?;
    Ok(id)
}

fn check_certificate_info(input: &mut DerInputStream, algorithm: &[u8]) -> DerResult<()> {
    let version = parse_version_and_serial_number(input)?;
    require(parse_algorithm_id(&mut input.value()?)? == algorithm)?;
    let issuer = parse_x500_name(input)?;
    validate_x500_name(issuer)?;
    parse_validity(input)?;
    let subject = parse_x500_name(input)?;
    if version == 0 {
        validate_x500_name(subject)?;
    }
    let mut public_key = input.value()?;
    require(public_key.tag == TAG_SEQUENCE)?;
    parse_algorithm_id(&mut public_key.input.value()?)?;
    if input.available() != 0 {
        require(version != 0)?;
        parse_extra_data(input, version)?;
    }
    Ok(())
}

fn parse_version_and_serial_number(input: &mut DerInputStream) -> DerResult<i32> {
    let mut version = 0;
    let mut value = input.value()?;
    if value.is_context_specific(0) {
        if value.is_constructed() {
            version = int_value(&value.input.value()?.big_integer()?)?;
        }
        value = input.value()?;
    }
    // serial number
    value.big_integer()?;
    Ok(version)
}

fn int_value(bytes: &[u8]) -> DerResult<i32> {
    let sign = match bytes.first() {
        Some(first) if first & 0x80 != 0 => 0xFF,
        _ => 0,
    };
    let start = bytes.iter().take_while(|&&byte| byte == sign).count();
    let digits = &bytes[start..];
    require(digits.len() <= 4)?;
    let value = digits
        .iter()
        .fold(if sign == 0 { 0i64 } else { -1 }, |value, &byte| {
            (value << 8) | i64::from(byte)
        });
    i32::try_from(value).map_err(|_| DerError::Io)
}

/// `None` stands for the null that Java returns at the end of the data.
fn parse_x500_name(input: &mut DerInputStream) -> DerResult<Option<DerValues>> {
    let before = input.clone();
    match input.sequence() {
        Ok(values) => Ok(Some(values)),
        Err(DerError::Io) if before.available() == 0 => Ok(None),
        // A name without its sequence header: everything left is taken as its
        // content, and `input` stays where the first attempt stopped.
        Err(DerError::Io) => DerInputStream::from_bytes(&encode(TAG_SEQUENCE, before.remaining()))?
            .sequence()
            .map(Some),
        Err(error) => Err(error),
    }
}

fn validate_x500_name(names: Option<DerValues>) -> DerResult<()> {
    for name in names.into_iter().flatten() {
        let name = name?;
        require(name.tag == TAG_SET)?;
        require(name.reopen()?.set()?.len() != 0)?;
    }
    Ok(())
}

fn parse_validity(input: &mut DerInputStream) -> DerResult<()> {
    let value = input.value()?;
    require(value.tag == TAG_SEQUENCE && value.input.available() != 0)?;
    let mut dates = value.reopen()?.sequence()?;
    require(dates.len() == 2)?;
    dates.try_for_each(|date| require(matches!(date?.tag, TAG_UTC_TIME | TAG_GENERALIZED_TIME)))
}

fn parse_extra_data(input: &mut DerInputStream, version: i32) -> DerResult<()> {
    let mut value = input.value()?;
    // issuerUniqueID
    if value.is_context_specific(1) {
        if input.available() == 0 {
            return Ok(());
        }
        value = input.value()?;
    }
    // subjectUniqueID
    if value.is_context_specific(2) {
        if input.available() == 0 {
            return Ok(());
        }
        input.value()?;
    }
    // Only version 3, stored as 2, may have extensions.
    require(version == 2)
}
