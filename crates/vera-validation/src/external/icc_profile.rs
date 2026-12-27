// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/external/ICCProfile.java

use md5::{Digest, Md5};
use vera_parser::stream::ByteStream;
use vera_parser::{Error, Result};

use super::{check_array_length, read_up_to};

const HEADER_LENGTH: usize = 128;
const TAG_INFO_LENGTH: usize = 12;
const REQUIRED_LENGTH: usize = 4;
const VERSION_BYTE: usize = 8;
const SUBVERSION_BYTE: usize = 9;
const DEVICE_CLASS_OFFSET: usize = 12;
const COLOR_SPACE_OFFSET: usize = 16;
const PROFILE_FLAGS_OFFSET: usize = 44;
const RENDERING_INTENT_OFFSET: usize = 64;
const PROFILE_ID_OFFSET: usize = 84;
const PROFILE_ID_LENGTH: usize = 16;
/// Reads in a row without data after which a stream counts as stuck.
const MAX_EMPTY_READS: usize = 1000;

/// The kind of Java stream a profile is read from. They differ in what a
/// negative offset does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    /// Bytes of the PDF file as they are: no filter, no encryption.
    File,
    /// Bytes held in memory, as for a profile inside a JPEG 2000 image.
    Memory,
    /// Output of a decoding or decryption filter.
    Filtered,
}

/// Header of an ICC profile. `N`, `Range` and `Alternate` are entries of the
/// PDF stream dictionary and not part of this type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IccProfile {
    header: Vec<u8>,
}

impl IccProfile {
    /// `stream` delivers the decoded data from the start. A stream that cannot
    /// be read gives an empty profile.
    pub fn new(stream: &mut dyn ByteStream, kind: StreamKind) -> Result<Self> {
        let mut header = vec![0; HEADER_LENGTH];
        let result = match stream.read(&mut header) {
            Ok(count) => {
                header.truncate(count.unwrap_or(0));
                TagReader::new(stream, kind).check_tags()
            }
            Err(error) => {
                header.clear();
                Err(error)
            }
        };
        match result {
            Err(error) if !error.is_io() => Err(error),
            _ => Ok(IccProfile { header }),
        }
    }

    pub fn device_class(&self) -> Option<String> {
        self.header_string(DEVICE_CLASS_OFFSET, REQUIRED_LENGTH)
    }

    pub fn color_space(&self) -> Option<String> {
        self.header_string(COLOR_SPACE_OFFSET, REQUIRED_LENGTH)
    }

    pub fn version(&self) -> Option<f64> {
        let major = self.header.get(VERSION_BYTE)?;
        // Java shifts the sign-extended byte: 0x80 gives 248, not 8.
        let minor = (self.header.get(SUBVERSION_BYTE)?.cast_signed() >> 4).cast_unsigned();
        format!("{major}.{minor}").parse().ok()
    }

    /// `getMD5()`: the profile ID or the computed digest, one char per byte.
    /// `open` returns the same stream as for [`IccProfile::new`].
    pub fn md5(
        &self,
        open: impl FnOnce() -> Result<Box<dyn ByteStream>>,
    ) -> Result<Option<String>> {
        if let Some(id) = self.header_string(PROFILE_ID_OFFSET, PROFILE_ID_LENGTH) {
            return Ok(Some(id));
        }
        let size = match self.header.first_chunk() {
            Some(size) => {
                let size = i32::from_be_bytes(*size);
                check_array_length(size)?;
                size.cast_unsigned() as usize
            }
            None => self.header.len(),
        };
        let profile = match read_profile(&mut *open()?, size) {
            Err(error) if error.is_io() => return Ok(None),
            profile => profile?,
        };
        if profile.len() != size {
            return Ok(None);
        }
        let mut digest = Md5::new();
        let mut position = 0;
        for (start, length) in [
            (PROFILE_FLAGS_OFFSET, REQUIRED_LENGTH),
            (RENDERING_INTENT_OFFSET, REQUIRED_LENGTH),
            (PROFILE_ID_OFFSET, PROFILE_ID_LENGTH),
        ] {
            let Some(unchanged) = profile.get(position..start) else {
                break;
            };
            if start + length > profile.len() {
                break;
            }
            digest.update(unchanged);
            digest.update(&[0; PROFILE_ID_LENGTH][..length]);
            position = start + length;
        }
        digest.update(&profile[position..]);
        Ok(latin1_unless_zero(&digest.finalize()))
    }

    fn header_string(&self, start: usize, length: usize) -> Option<String> {
        latin1_unless_zero(self.header.get(start..start + length)?)
    }
}

fn latin1_unless_zero(bytes: &[u8]) -> Option<String> {
    if bytes.iter().all(|&byte| byte == 0) {
        return None;
    }
    Some(bytes.iter().map(|&byte| char::from(byte)).collect())
}

/// `getICCProfileBytes`: shorter than `size` if the stream ends before.
fn read_profile(stream: &mut dyn ByteStream, size: usize) -> Result<Vec<u8>> {
    let mut profile = Vec::new();
    let mut chunk = [0; 2048];
    let mut empty_reads = 0;
    while let Some(count) = stream.read(&mut chunk)? {
        profile.extend_from_slice(&chunk[..count]);
        if profile.len() >= size {
            profile.truncate(size);
            break;
        }
        empty_reads = if count == 0 { empty_reads + 1 } else { 0 };
        if empty_reads > MAX_EMPTY_READS {
            return Err(Error::Limit("stream reads without data"));
        }
    }
    Ok(profile)
}

/// Follows `parseTags`. No rule reads the description or the copyright, but the
/// constructor does, and a bad length there ends the validation.
struct TagReader<'a> {
    stream: &'a mut dyn ByteStream,
    kind: StreamKind,
    /// The last value. A short read leaves the rest as it was.
    word: [u8; REQUIRED_LENGTH],
}

impl<'a> TagReader<'a> {
    fn new(stream: &'a mut dyn ByteStream, kind: StreamKind) -> Self {
        TagReader {
            stream,
            kind,
            word: [0; REQUIRED_LENGTH],
        }
    }

    /// False if the stream delivers less than a whole word.
    fn read_word(&mut self) -> Result<bool> {
        Ok(self.stream.read(&mut self.word)? == Some(REQUIRED_LENGTH))
    }

    fn skip(&mut self, size: usize) -> Result<bool> {
        Ok(self.stream.skip(size)? == size)
    }

    fn int(&self) -> i32 {
        i32::from_be_bytes(self.word)
    }

    /// Two words. Java compares the number of bytes only after both reads.
    fn read_pair(&mut self) -> Result<Option<(i32, i32)>> {
        let has_first = self.read_word()?;
        let first = self.int();
        let has_second = self.read_word()?;
        Ok((has_first && has_second).then_some((first, self.int())))
    }

    fn check_tags(&mut self) -> Result<()> {
        self.stream.reset()?;
        if !self.skip(HEADER_LENGTH)? || !self.read_word()? {
            return Ok(());
        }
        let mut description = (0, 0);
        let mut copyright = (0, 0);
        for _ in 0..self.int() {
            let has_name = self.read_word()?;
            let is_complete = match &self.word {
                b"desc" | b"cprt" => {
                    let is_description = self.word == *b"desc";
                    match self.read_pair()? {
                        Some(place) if is_description => description = place,
                        Some(place) => copyright = place,
                        None => return Ok(()),
                    }
                    true
                }
                _ => self.skip(TAG_INFO_LENGTH - REQUIRED_LENGTH)?,
            };
            if !has_name || !is_complete {
                return Ok(());
            }
        }
        self.check_tag(description, false)?;
        self.check_tag(copyright, true)
    }

    /// `getTagValue`
    fn check_tag(&mut self, (offset, length): (i32, i32), is_copyright: bool) -> Result<()> {
        if length == 0 {
            return Ok(());
        }
        self.stream.reset()?;
        let Ok(start) = usize::try_from(offset) else {
            return Err(negative_offset_error(offset, self.kind));
        };
        if !self.skip(start)? || !self.read_word()? {
            return Ok(());
        }
        match &self.word {
            b"mluc" => self.check_multi_localized(),
            b"desc" => {
                if self.skip(REQUIRED_LENGTH)? && self.read_word()? {
                    self.read_text(self.int())?;
                }
                Ok(())
            }
            _ if is_copyright => self.read_text(length.wrapping_sub(4)),
            _ => Ok(()),
        }
    }

    fn check_multi_localized(&mut self) -> Result<()> {
        let is_complete = self.skip(REQUIRED_LENGTH)? & self.read_word()?;
        if !(self.skip(REQUIRED_LENGTH)? && is_complete) {
            return Ok(());
        }
        for _ in 0..self.int() {
            let has_name = self.read_word()?;
            if self.word != *b"enUS" {
                if !(self.skip(REQUIRED_LENGTH * 2)? && has_name) {
                    return Ok(());
                }
                continue;
            }
            let Some((length, offset)) = self.read_pair()?.filter(|_| has_name) else {
                return Ok(());
            };
            self.stream.reset()?;
            let Ok(start) = usize::try_from(offset) else {
                if self.kind == StreamKind::Memory {
                    // The buffer for the text is created before the read fails.
                    check_array_length(length)?;
                }
                return Err(negative_offset_error(offset, self.kind));
            };
            self.skip(start)?;
            return self.read_text(length);
        }
        Ok(())
    }

    fn read_text(&mut self, length: i32) -> Result<()> {
        check_array_length(length)?;
        read_up_to(self.stream, length.cast_unsigned() as usize)?;
        Ok(())
    }
}

fn negative_offset_error(offset: i32, kind: StreamKind) -> Error {
    match kind {
        StreamKind::File | StreamKind::Memory => Error::io("negative offset"),
        StreamKind::Filtered => Error::runtime(format!("NegativeArraySizeException: {offset}")),
    }
}
