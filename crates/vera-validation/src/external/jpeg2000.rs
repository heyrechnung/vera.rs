// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/external/JPEG2000.java

use vera_parser::Result;
use vera_parser::source::{ByteSource, SeekableInput, SourceKind};
use vera_parser::stream::ByteStream;

use super::{IccProfile, StreamKind, check_array_length, read_up_to};

const SIGNATURE: [u8; 12] = [
    0x00, 0x00, 0x00, 0x0C, 0x6A, 0x50, 0x20, 0x20, 0x0D, 0x0A, 0x87, 0x0A,
];

/// Color space of an image that has no usable `/ColorSpace` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JpxColorSpace {
    DeviceCmyk,
    /// CIELab with the D50 white point 0.9642, 1.0, 0.8251.
    Lab,
    IccBased {
        number_of_components: i32,
        /// Bytes of the embedded profile, [`StreamKind::Memory`].
        profile: Option<Vec<u8>>,
    },
}

/// The values of a JP2 header; [`Default`] is what a broken image reports.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Jpeg2000 {
    pub number_of_color_channels: i64,
    pub number_of_color_space_specs: i64,
    pub number_of_color_spaces_with_approx_field: i64,
    pub colr_method: i64,
    pub colr_enum_cs: Option<i64>,
    pub bit_depth: i64,
    pub bpcc_box_present: bool,
    pub image_color_space: Option<JpxColorSpace>,
}

impl Jpeg2000 {
    /// `fromStream`. `stream` delivers the raw data, before any filter of the
    /// PDF. Fails only where Java throws a `RuntimeException` or runs out of
    /// memory.
    pub fn from_stream(stream: &mut dyn ByteStream) -> Result<Self> {
        let mut result = Jpeg2000::default();
        match read_jp2(&mut BoxReader { stream }, &mut result) {
            Err(error) if !error.is_io() => Err(error),
            _ => Ok(result),
        }
    }
}

fn read_jp2(reader: &mut BoxReader, result: &mut Jpeg2000) -> Result<()> {
    if reader.read()? == Some(SIGNATURE)
        && let Some(header_left) = find_header(reader)?
    {
        parse_header(reader, header_left, result)?;
    }
    Ok(())
}

/// Java never repeats a short read: a value that crosses the block of a
/// decryption filter counts as missing.
struct BoxReader<'a> {
    stream: &'a mut dyn ByteStream,
}

struct BoxHeader {
    kind: [u8; 4],
    /// Length field, with the size of this header included.
    length: i64,
    /// Bytes of this header.
    size: i64,
}

impl BoxReader<'_> {
    fn read<const N: usize>(&mut self) -> Result<Option<[u8; N]>> {
        let mut value = [0; N];
        let count = self.stream.read(&mut value)?;
        Ok((count == Some(N)).then_some(value))
    }

    fn read_vec(&mut self, length: usize) -> Result<Option<Vec<u8>>> {
        let value = read_up_to(self.stream, length)?;
        Ok((value.len() == length).then_some(value))
    }

    /// `skipBytes`: stops at the end of the data, zero and negative counts do
    /// nothing.
    fn skip(&mut self, count: i64) -> Result<()> {
        if let Ok(count) = usize::try_from(count) {
            self.stream.skip(count)?;
        }
        Ok(())
    }

    fn read_box_header(&mut self) -> Result<Option<BoxHeader>> {
        let Some(length) = self.read()? else {
            return Ok(None);
        };
        let Some(kind) = self.read()? else {
            return Ok(None);
        };
        let length = u32::from_be_bytes(length);
        if length != 1 {
            return Ok(Some(BoxHeader {
                kind,
                length: length.into(),
                size: 8,
            }));
        }
        let length = self.read()?;
        Ok(length.map(|length| BoxHeader {
            kind,
            length: i64::from_be_bytes(length),
            size: 16,
        }))
    }
}

/// Length of the content of the `jp2h` box, 0 if it extends to the end of the
/// data.
fn find_header(reader: &mut BoxReader) -> Result<Option<i64>> {
    while let Some(header) = reader.read_box_header()? {
        let left = header.length.wrapping_sub(header.size);
        if header.kind == *b"jp2h" {
            return Ok(match header.length {
                0 => Some(0),
                _ => (left > 0).then_some(left),
            });
        }
        if header.length == 0 || left < 0 {
            return Ok(None);
        }
        reader.skip(left)?;
    }
    Ok(None)
}

#[derive(Default)]
struct ColrBoxes {
    first_method: Option<i64>,
    first_enum_cs: Option<i64>,
    /// `Some(None)`: a color space was given but is unknown.
    first_color_space: Option<Option<JpxColorSpace>>,
    approx_method: Option<i64>,
    approx_enum_cs: Option<i64>,
    approx_color_space: Option<JpxColorSpace>,
}

fn parse_header(reader: &mut BoxReader, header_left: i64, result: &mut Jpeg2000) -> Result<()> {
    let mut colr = ColrBoxes::default();
    read_header_boxes(reader, header_left, result, &mut colr)?;
    if result.number_of_color_spaces_with_approx_field > 0 {
        result.colr_method = colr.approx_method.unwrap_or_default();
        result.colr_enum_cs = colr.approx_enum_cs;
        result.image_color_space = colr.approx_color_space;
    } else if result.number_of_color_space_specs == 1 {
        result.colr_method = colr.first_method.unwrap_or_default();
        result.colr_enum_cs = colr.first_enum_cs;
        result.image_color_space = colr.first_color_space.flatten();
    }
    Ok(())
}

/// Stops at the first broken box and keeps what was read before.
fn read_header_boxes(
    reader: &mut BoxReader,
    header_left: i64,
    result: &mut Jpeg2000,
    colr: &mut ColrBoxes,
) -> Result<()> {
    let to_end = header_left == 0;
    let mut left_in_header = header_left;
    while let Some(header) = reader.read_box_header()? {
        let length = header.length;
        if length < 0 || (!to_end && (length == 0 || length > left_in_header)) {
            break;
        }
        let left_in_box = length - header.size;
        match &header.kind {
            b"ihdr" => {
                if left_in_box != 14 && length != 0 {
                    break;
                }
                reader.skip(8)?;
                let Some(channels) = reader.read()? else {
                    break;
                };
                result.number_of_color_channels = u16::from_be_bytes(channels).into();
                let Some([bit_depth]) = reader.read()? else {
                    break;
                };
                result.bit_depth = i64::from(bit_depth.cast_signed()) + 1;
                reader.skip(3)?;
            }
            b"bpcc" => {
                result.bpcc_box_present = true;
                reader.skip(left_in_box)?;
            }
            b"colr" => {
                if left_in_box < 3 {
                    break;
                }
                result.number_of_color_space_specs += 1;
                if read_colr_box(reader, left_in_box, result, colr)?.is_none() {
                    break;
                }
            }
            _ => reader.skip(left_in_box)?,
        }
        // With `to_end` the value is not used and may leave the range.
        left_in_header = left_in_header.wrapping_sub(length);
        if (to_end && length == 0) || (!to_end && left_in_header == 0) {
            break;
        }
    }
    Ok(())
}

/// `None` if the box is broken.
fn read_colr_box(
    reader: &mut BoxReader,
    left_in_box: i64,
    result: &mut Jpeg2000,
    colr: &mut ColrBoxes,
) -> Result<Option<()>> {
    let Some([method]) = reader.read()? else {
        return Ok(None);
    };
    colr.first_method.get_or_insert(method.into());
    reader.skip(1)?;
    let Some([approx]) = reader.read()? else {
        return Ok(None);
    };
    let has_approx = approx == 1;
    if has_approx {
        result.number_of_color_spaces_with_approx_field += 1;
        colr.approx_method.get_or_insert(method.into());
    }
    let mut left = left_in_box - 3;
    match method {
        1 => {
            if left < 4 {
                return Ok(None);
            }
            let Some(enum_cs) = reader.read()? else {
                return Ok(None);
            };
            left -= 4;
            let enum_cs = u32::from_be_bytes(enum_cs);
            if colr.first_enum_cs.is_none() {
                colr.first_enum_cs = Some(enum_cs.into());
                // Replaces the color space of a profile from an earlier box.
                colr.first_color_space = Some(color_space_from_enum(enum_cs));
            }
            if has_approx && colr.approx_enum_cs.is_none() {
                colr.approx_enum_cs = Some(enum_cs.into());
                colr.approx_color_space = color_space_from_enum(enum_cs);
            }
        }
        2 => {
            // Java casts to int: a huge box may give a small or negative length.
            let length = left as i32;
            check_array_length(length)?;
            let Some(profile) = reader.read_vec(length.cast_unsigned() as usize)? else {
                return Ok(None);
            };
            left -= i64::from(length);
            if colr.first_color_space.is_none() {
                colr.first_color_space = Some(color_space_from_profile(&profile)?);
            }
            if has_approx && colr.approx_color_space.is_none() {
                colr.approx_color_space = color_space_from_profile(&profile)?;
            }
        }
        _ => {}
    }
    reader.skip(left)?;
    Ok(Some(()))
}

fn color_space_from_enum(enum_cs: u32) -> Option<JpxColorSpace> {
    let number_of_components = match enum_cs {
        12 => return Some(JpxColorSpace::DeviceCmyk),
        14 => return Some(JpxColorSpace::Lab),
        17 => 1,
        16 | 18 | 20 | 21 | 24 => 3,
        _ => return None,
    };
    Some(JpxColorSpace::IccBased {
        number_of_components,
        profile: None,
    })
}

fn color_space_from_profile(profile: &[u8]) -> Result<Option<JpxColorSpace>> {
    let number_of_components = match profile.get(16..20) {
        Some(b"GRAY") => 1,
        Some(b"2CLR") => 2,
        Some(
            b"XYZ " | b"Lab " | b"Luv " | b"YCbr" | b"Yxy " | b"RGB " | b"HSV " | b"HLS " | b"CMY "
            | b"3CLR",
        ) => 3,
        Some(b"CMYK" | b"4CLR") => 4,
        Some(b"5CLR") => 5,
        Some(b"6CLR") => 6,
        Some(b"7CLR") => 7,
        Some(b"8CLR") => 8,
        Some(b"9CLR") => 9,
        Some(b"ACLR") => 10,
        Some(b"BCLR") => 11,
        Some(b"CCLR") => 12,
        Some(b"DCLR") => 13,
        Some(b"ECLR") => 14,
        Some(b"FCLR") => 15,
        _ => return Ok(None),
    };
    // PDICCBased creates an ICCProfile at once, which may fail.
    let source = ByteSource::new(profile.into(), SourceKind::Memory);
    IccProfile::new(&mut SeekableInput::new(source), StreamKind::Memory)?;
    Ok(Some(JpxColorSpace::IccBased {
        number_of_components,
        profile: Some(profile.to_vec()),
    }))
}
