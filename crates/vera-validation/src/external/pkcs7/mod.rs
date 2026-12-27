// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-library v1.30.4: org/verapdf/pdfa/parsers/pkcs7/PKCS7.java

mod certificate;
mod der;
mod indefinite_length;
mod input_buffer;

use vera_parser::{Error, Result};

use certificate::check_certificate;
use der::{DerInputStream, DerValue, DerValues, TAG_SEQUENCE, TAG_SET};

const SIGNED_DATA_OID: [u8; 9] = [42, 134, 72, 134, 247, 13, 1, 7, 2];
const OLD_SIGNED_DATA_OID: [u8; 9] = [42, 134, 72, 195, 251, 77, 1, 7, 2];

/// How an exception leaves the original DER reader.
#[derive(Debug, PartialEq)]
enum DerError {
    /// `IOException` or `CertificateException`: another way to read the data
    /// may follow.
    Io,
    /// `ArrayIndexOutOfBoundsException`: the data counts as empty at once.
    ArrayIndex,
    /// Everything that `GFPKCSDataObject` does not catch.
    Fatal(Error),
}

type DerResult<T> = std::result::Result<T, DerError>;

fn fatal(message: &str) -> DerError {
    DerError::Fatal(Error::runtime(message))
}

/// What the rules need from the `Contents` of a signature.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pkcs7 {
    pub signer_infos_length: usize,
    /// `getsigningCertificatePresent()`: at least one certificate was read.
    pub has_certificates: bool,
}

impl Pkcs7 {
    /// Data that cannot be read gives the default value. Fails only where Java
    /// throws an exception that ends the validation.
    pub fn new(bytes: &[u8]) -> Result<Self> {
        let mut result = Pkcs7::default();
        match result.parse(bytes) {
            Ok(()) => Ok(result),
            Err(DerError::Io | DerError::ArrayIndex) => Ok(Pkcs7::default()),
            Err(DerError::Fatal(error)) => Err(error),
        }
    }

    fn parse(&mut self, bytes: &[u8]) -> DerResult<()> {
        let mut input = DerInputStream::from_bytes(bytes)?;
        match self.parse_content(&mut input, false) {
            Err(DerError::Io) => {
                input.reset();
                self.parse_content(&mut input, true)
            }
            result => result,
        }
    }

    fn parse_content(&mut self, input: &mut DerInputStream, old_style: bool) -> DerResult<()> {
        let info = ContentInfo::new(input, old_style)?;
        if info.content_type == SIGNED_DATA_OID {
            self.parse_signed_data(info.content)
        } else if info.content_type == OLD_SIGNED_DATA_OID {
            self.parse_old_signed_data(info.content)
        } else {
            *self = Pkcs7::default();
            Ok(())
        }
    }

    fn parse_signed_data(&mut self, content: Option<DerValue>) -> DerResult<()> {
        let mut input = parse_data_before_certificates(content)?;
        if input.peek()? == 0xA0 {
            let values = input.implicit_set()?;
            self.has_certificates = false;
            for value in values {
                let value = value?;
                if value.tag == TAG_SEQUENCE {
                    check_certificate(value)?;
                    self.has_certificates = true;
                }
            }
        }
        if input.peek()? == 0xA1 {
            input.implicit_set()?;
        }
        self.signer_infos_length = input.set()?.len();
        Ok(())
    }

    fn parse_old_signed_data(&mut self, content: Option<DerValue>) -> DerResult<()> {
        let mut input = parse_data_before_certificates(content)?;
        let values = input.set()?;
        self.has_certificates = false;
        for value in values {
            check_certificate(value?)?;
            self.has_certificates = true;
        }
        // revocation lists
        input.set()?;
        self.signer_infos_length = input.set()?.len();
        Ok(())
    }
}

/// Skips version, algorithms and the inner content.
fn parse_data_before_certificates(content: Option<DerValue>) -> DerResult<DerInputStream> {
    let content =
        content.ok_or_else(|| fatal("NullPointerException: signed data without content"))?;
    if content.tag != TAG_SET && content.tag != TAG_SEQUENCE {
        return Err(DerError::Io);
    }
    let mut input = content.input;
    input.skip_integer()?;
    input.set()?;
    ContentInfo::new(&mut input, false)?;
    Ok(input)
}

struct ContentInfo {
    content_type: Vec<u8>,
    content: Option<DerValue>,
}

impl ContentInfo {
    fn new(input: &mut DerInputStream, old_style: bool) -> DerResult<Self> {
        let mut info: DerValues = input.sequence()?;
        let count = info.len();
        if count != 1 && count != 2 {
            return Err(DerError::Io);
        }
        let content_type = info.next().ok_or(DerError::Io)??.reopen()?.oid()?;
        let content = info.next().transpose()?;
        let content = if old_style {
            Some(content.ok_or(DerError::ArrayIndex)?)
        } else if let Some(content) = content {
            let mut values = content.reopen()?.implicit_set()?;
            Some(values.next().ok_or(DerError::ArrayIndex)??)
        } else {
            None
        };
        Ok(ContentInfo {
            content_type,
            content,
        })
    }
}
