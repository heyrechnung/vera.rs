// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//! Replaces embedded files with an incremental update (ISO 32000-1, 7.5.6).

use std::fmt;
use std::io::Write;

use md5::{Digest, Md5};

use crate::cos::{CosArray, CosDictionary, CosKey, CosObject, CosString, CosValue};
use crate::document::{ObjectLocation, XrefKind};
use crate::source::ByteSource;
use crate::{Document, Error, OpenOptions};

/// An entry of a classic table has ten digits for the offset.
const MAX_TABLE_OFFSET: u64 = 9_999_999_999;
/// veraPDF, and with it this crate, reads larger offsets in an xref stream as
/// negative numbers.
const MAX_STREAM_OFFSET: u64 = i32::MAX as u64;
/// Widths of type, offset and generation in an xref stream.
const XREF_STREAM_WIDTHS: [i64; 3] = [1, 4, 2];

/// Trailer entries that only describe the section they stand in.
const SECTION_KEYS: [&str; 13] = [
    "Type",
    "Size",
    "Prev",
    "XRefStm",
    "Index",
    "W",
    "Length",
    "Filter",
    "DecodeParms",
    "F",
    "FFilter",
    "FDecodeParms",
    "DL",
];

/// Entries of a stream dictionary that describe how the old bytes are stored.
const ENCODING_KEYS: [&str; 6] = [
    "Filter",
    "DecodeParms",
    "F",
    "FFilter",
    "FDecodeParms",
    "DL",
];

#[derive(Debug, Clone, Default)]
pub struct UpdateOptions {
    /// Written as `ModDate` of the embedded file. Without it the new stream has
    /// no `ModDate`, because the old one is no longer true.
    pub modification_date: Option<PdfDate>,
}

/// Local time and its distance from UTC. `Display` writes the PDF format
/// `D:YYYYMMDDHHmmSS+HH'mm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdfDate {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// Positive east of Greenwich.
    pub utc_offset_minutes: i16,
}

impl PdfDate {
    pub fn is_valid(&self) -> bool {
        let is_leap_year = self.year.is_multiple_of(4)
            && (!self.year.is_multiple_of(100) || self.year.is_multiple_of(400));
        let days = match self.month {
            2 if is_leap_year => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        self.year <= 9999
            && (1..=12).contains(&self.month)
            && (1..=days).contains(&self.day)
            && self.hour < 24
            && self.minute < 60
            && self.second < 60
            && self.utc_offset_minutes.unsigned_abs() < 24 * 60
    }
}

impl fmt::Display for PdfDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.utc_offset_minutes < 0 {
            '-'
        } else {
            '+'
        };
        let offset = self.utc_offset_minutes.unsigned_abs();
        write!(
            f,
            "D:{:04}{:02}{:02}{:02}{:02}{:02}{sign}{:02}'{:02}",
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            self.second,
            offset / 60,
            offset % 60
        )
    }
}

/// Why a document cannot be updated.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum UpdateError {
    /// Encrypted documents are not supported.
    Encrypted,
    /// [`Document::embedded_files`] lists no stream with this key.
    NotAnEmbeddedFile(CosKey),
    InvalidDate(PdfDate),
    /// The xref or the trailer contradicts the rest of the file.
    DamagedXref(String),
    /// The new file would need a larger offset or object number than the xref
    /// can hold.
    OutOfRange(&'static str),
    /// The document cannot be read.
    Read(Error),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpdateError::Encrypted => f.write_str("encrypted documents cannot be updated"),
            UpdateError::NotAnEmbeddedFile(key) => {
                write!(f, "{key} is not the stream of an embedded file")
            }
            UpdateError::InvalidDate(date) => write!(f, "invalid modification date {date}"),
            UpdateError::DamagedXref(reason) => write!(f, "damaged xref: {reason}"),
            UpdateError::OutOfRange(value) => write!(f, "{value} is too large for the xref"),
            UpdateError::Read(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for UpdateError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            UpdateError::Read(error) => Some(error),
            _ => None,
        }
    }
}

impl From<Error> for UpdateError {
    fn from(error: Error) -> Self {
        UpdateError::Read(error)
    }
}

type Result<T> = std::result::Result<T, UpdateError>;

impl Document {
    /// Returns the whole file with `data` as the new content of the embedded
    /// file stream `key`. The bytes of this document come first and unchanged,
    /// the update follows them. The document itself keeps the old content.
    ///
    /// Everything that refers to the stream leads to the new content. If a file
    /// specification with this stream has another one, for example different
    /// streams for `F` and `UF`, both get the new content.
    ///
    /// The second element of the file identifier is new, as ISO 32000-1, 14.4
    /// asks for: it is the MD5 of the bytes before the new xref. A trailer
    /// without an identifier stays without one.
    pub fn replace_embedded_file(
        &self,
        key: CosKey,
        data: &[u8],
        options: &UpdateOptions,
    ) -> Result<Vec<u8>> {
        if self.is_encrypted() {
            return Err(UpdateError::Encrypted);
        }
        if let Some(date) = options.modification_date.filter(|date| !date.is_valid()) {
            return Err(UpdateError::InvalidDate(date));
        }
        let mut keys: Vec<CosKey> = self
            .embedded_files()?
            .into_iter()
            .filter(|file| file.streams.contains(&key))
            .flat_map(|file| file.streams)
            .collect();
        if keys.is_empty() {
            return Err(UpdateError::NotAnEmbeddedFile(key));
        }
        keys.sort();
        keys.dedup();

        let mut update = IncrementalUpdate::new(self)?;
        for &key in &keys {
            check_xref_entry(self, key)?;
            let object = self.object(key)?;
            let old = object.as_dictionary().cloned().unwrap_or_default();
            update.add_stream(key, &stream_dictionary(self, old, data, options)?, data)?;
        }
        let file = update.finish()?;
        check_updated_file(self, &file, &keys, data)?;
        Ok(file)
    }
}

/// The reader accepts an entry that leads to another object. An update would
/// then copy the dictionary of the wrong one.
fn check_xref_entry(document: &Document, key: CosKey) -> Result<()> {
    let damaged = |reason: &str| Err(UpdateError::DamagedXref(format!("{key} {reason}")));
    let has_newer_generation = document
        .keys()
        .any(|other| other.number == key.number && other.generation > key.generation);
    if has_newer_generation {
        return damaged("has a newer generation");
    }
    let Some(ObjectLocation::Offset(offset)) = document.location(key) else {
        return damaged("is a stream inside an object stream");
    };
    let header = usize::try_from(offset.saturating_add(header_offset(document) as i64))
        .ok()
        .and_then(|start| document.source().as_slice().get(start..))
        .and_then(object_header);
    let expected = (i64::from(key.number), i64::from(key.generation));
    if header != Some(expected) {
        return damaged("is not where the xref says");
    }
    Ok(())
}

/// Number and generation of the `n g obj` that `bytes` starts with.
fn object_header(bytes: &[u8]) -> Option<(i64, i64)> {
    const MAX_HEADER_BYTES: usize = 1024;
    let bytes = &bytes[..bytes.len().min(MAX_HEADER_BYTES)];
    let (number, rest) = leading_number(bytes.trim_ascii_start())?;
    let (generation, rest) = leading_number(rest.trim_ascii_start())?;
    rest.trim_ascii_start()
        .starts_with(b"obj")
        .then_some((number, generation))
}

fn leading_number(bytes: &[u8]) -> Option<(i64, &[u8])> {
    let end = bytes
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    let (digits, rest) = bytes.split_at(end);
    let number = std::str::from_utf8(digits).ok()?.parse().ok()?;
    Some((number, rest))
}

fn header_offset(document: &Document) -> u64 {
    u64::try_from(document.header().header_offset()).unwrap_or(0)
}

/// The entries of `old` that are still true for `data`.
fn stream_dictionary(
    document: &Document,
    old: CosDictionary,
    data: &[u8],
    options: &UpdateOptions,
) -> Result<CosDictionary> {
    let mut dictionary = old;
    let params = document.direct(&dictionary.key("Params"))?;
    let mut params = params.as_dictionary().cloned().unwrap_or_default();
    let size = data.len() as i64;
    params.set_integer_key("Size", size);
    params.set_key("CheckSum", hex_string(&Md5::digest(data)));
    params.remove_key("ModDate");
    if let Some(date) = options.modification_date {
        params.set_string_key("ModDate", &date.to_string());
    }
    for key in ENCODING_KEYS {
        dictionary.remove_key(key);
    }
    dictionary.set_key("Params", params);
    dictionary.set_integer_key("Length", size);
    Ok(dictionary)
}

/// Opens the new file and compares it with the old one.
fn check_updated_file(
    document: &Document,
    file: &[u8],
    keys: &[CosKey],
    data: &[u8],
) -> Result<()> {
    let options = OpenOptions {
        limits: Some(document.limits().clone()),
        ..OpenOptions::default()
    };
    let updated = Document::open_source(
        ByteSource::new(file.into(), document.source().kind()),
        &options,
    )?;
    for &key in keys {
        let object = updated.object(key)?;
        let content = object.as_stream().map(|stream| stream.source().as_slice());
        if content != Some(data) {
            return Err(UpdateError::DamagedXref(format!(
                "{key} does not lead to the new content"
            )));
        }
    }
    let is_kept = |(key, location)| keys.contains(&key) || updated.location(key) == Some(location);
    if !document.xref_entries().all(is_kept) {
        return Err(UpdateError::DamagedXref(
            "the update changes the location of other objects".into(),
        ));
    }
    Ok(())
}

struct XrefEntry {
    key: CosKey,
    offset: u64,
}

/// The original file with new objects behind it.
struct IncrementalUpdate<'a> {
    document: &'a Document,
    file: Vec<u8>,
    header_offset: u64,
    /// Ascending by object number.
    entries: Vec<XrefEntry>,
}

impl<'a> IncrementalUpdate<'a> {
    fn new(document: &'a Document) -> Result<Self> {
        let mut file = document.source().as_slice().to_vec();
        if !matches!(file.last(), Some(b'\r' | b'\n')) {
            file.push(b'\n');
        }
        Ok(IncrementalUpdate {
            document,
            file,
            header_offset: header_offset(document),
            entries: Vec::new(),
        })
    }

    fn add_stream(&mut self, key: CosKey, dictionary: &CosDictionary, data: &[u8]) -> Result<()> {
        let offset = self.next_offset()?;
        self.entries.push(XrefEntry { key, offset });
        self.write_stream(key, dictionary, data);
        Ok(())
    }

    fn write_stream(&mut self, key: CosKey, dictionary: &CosDictionary, data: &[u8]) {
        self.write(format_args!("{} {} obj\n", key.number, key.generation));
        write_dictionary(&mut self.file, dictionary);
        self.file.extend_from_slice(b"\nstream\n");
        self.file.extend_from_slice(data);
        self.file.extend_from_slice(b"\nendstream\nendobj\n");
    }

    fn write(&mut self, text: fmt::Arguments<'_>) {
        write(&mut self.file, text);
    }

    /// Offset of the end of the file, as the xref counts it.
    fn next_offset(&self) -> Result<u64> {
        let max = match self.document.last_xref_kind() {
            XrefKind::Table => MAX_TABLE_OFFSET,
            XrefKind::Stream => MAX_STREAM_OFFSET,
        };
        checked_offset(self.file.len() as u64, self.header_offset, max)
    }

    fn finish(mut self) -> Result<Vec<u8>> {
        let mut trailer = self.trailer()?;
        let start_xref = self.next_offset()?;
        match self.document.last_xref_kind() {
            XrefKind::Table => self.write_table(&trailer),
            XrefKind::Stream => self.write_xref_stream(&mut trailer, start_xref)?,
        }
        self.write(format_args!("startxref\n{start_xref}\n%%EOF"));
        Ok(self.file)
    }

    /// The entries of the newest trailer with new values for `Size`, `Prev` and
    /// `ID`. `XRefStm` is not copied: `Prev` leads to the section that has it.
    fn trailer(&self) -> Result<CosDictionary> {
        let document = self.document;
        let newest = document
            .last_xref_stream()
            .unwrap_or(document.trailer().object());
        let mut trailer = newest.as_dictionary().cloned().unwrap_or_default();
        for key in SECTION_KEYS {
            trailer.remove_key(key);
        }
        let size = document.trailer().size()?.unwrap_or(0);
        let next_number = i64::from(document.last_key_number()) + 1;
        trailer.set_integer_key("Size", size.max(next_number));
        trailer.set_integer_key("Prev", self.previous_section()?);

        let id = document.direct(&trailer.key("ID"))?;
        if let Some([first, second]) = id.as_array().map(CosArray::items) {
            let first = document.direct(first)?;
            let second = document.direct(second)?;
            if let (Some(first), Some(_)) = (first.as_string(), second.as_string()) {
                let id = vec![
                    hex_string(first.as_bytes()),
                    hex_string(&Md5::digest(&self.file)),
                ];
                trailer.set_array_key("ID", id);
            }
        }
        Ok(trailer)
    }

    /// Where the newest section starts. The reader also accepts whitespace in
    /// front of it, others may not.
    fn previous_section(&self) -> Result<i64> {
        let start = self.document.last_trailer_offset();
        let whitespace = usize::try_from(start)
            .ok()
            .and_then(|start| self.document.source().as_slice().get(start..))
            .map_or(0, |bytes| bytes.len() - bytes.trim_ascii_start().len());
        let offset = start + whitespace as i64 - self.header_offset as i64;
        if offset <= 0 {
            return Err(UpdateError::DamagedXref(
                "the newest section precedes the header".into(),
            ));
        }
        Ok(offset)
    }

    fn write_table(&mut self, trailer: &CosDictionary) {
        self.file.extend_from_slice(b"xref\n");
        for section in subsections(&self.entries) {
            write(
                &mut self.file,
                format_args!("{} {}\n", section[0].key.number, section.len()),
            );
            for XrefEntry { key, offset } in section {
                write(
                    &mut self.file,
                    format_args!("{offset:010} {:05} n \n", key.generation),
                );
            }
        }
        self.file.extend_from_slice(b"trailer\n");
        write_dictionary(&mut self.file, trailer);
        self.file.push(b'\n');
    }

    fn write_xref_stream(&mut self, trailer: &mut CosDictionary, offset: u64) -> Result<()> {
        let number = trailer.integer_key("Size").unwrap_or(0);
        let key = i32::try_from(number)
            .ok()
            .filter(|&number| number < i32::MAX)
            .map(|number| CosKey::new(number, 0))
            .ok_or(UpdateError::OutOfRange("the object number"))?;
        self.entries.push(XrefEntry { key, offset });

        let mut data = Vec::new();
        for XrefEntry { key, offset } in &self.entries {
            let offset =
                u32::try_from(*offset).map_err(|_| UpdateError::OutOfRange("the offset"))?;
            let generation = u16::try_from(key.generation)
                .map_err(|_| UpdateError::OutOfRange("the generation"))?;
            data.push(1);
            data.extend_from_slice(&offset.to_be_bytes());
            data.extend_from_slice(&generation.to_be_bytes());
        }
        let index = subsections(&self.entries)
            .flat_map(|section| [i64::from(section[0].key.number), section.len() as i64])
            .map(CosObject::from)
            .collect();
        trailer.set_name_key("Type", "XRef");
        trailer.set_integer_key("Size", number + 1);
        trailer.set_array_key("Index", index);
        trailer.set_array_key("W", XREF_STREAM_WIDTHS.map(CosObject::from).to_vec());
        trailer.set_integer_key("Length", data.len() as i64);
        self.write_stream(key, trailer, &data);
        Ok(())
    }
}

fn checked_offset(position: u64, header_offset: u64, max: u64) -> Result<u64> {
    let offset = position.saturating_sub(header_offset);
    if offset > max {
        return Err(UpdateError::OutOfRange("the offset"));
    }
    Ok(offset)
}

/// Splits the entries where a number is missing.
fn subsections(entries: &[XrefEntry]) -> impl Iterator<Item = &[XrefEntry]> {
    entries.chunk_by(|entry, next| entry.key.number.checked_add(1) == Some(next.key.number))
}

fn hex_string(bytes: &[u8]) -> CosObject {
    CosString::new(bytes, true).into()
}

fn write(file: &mut Vec<u8>, text: fmt::Arguments<'_>) {
    // writing to a vector does not fail
    let _ = file.write_fmt(text);
}

fn write_dictionary(file: &mut Vec<u8>, dictionary: &CosDictionary) {
    file.extend_from_slice(b"<<");
    for (key, value) in dictionary {
        write(file, format_args!(" {key} "));
        write_object(file, value);
    }
    file.extend_from_slice(b" >>");
}

fn write_object(file: &mut Vec<u8>, object: &CosObject) {
    match object.value() {
        // a stream is always an indirect object
        CosValue::Empty | CosValue::Null | CosValue::Stream(_) => file.extend_from_slice(b"null"),
        CosValue::Boolean(value) => write(file, format_args!("{value}")),
        CosValue::Integer(value) => write(file, format_args!("{value}")),
        // without a point it would become an integer
        CosValue::Real(value) if value.fract() == 0.0 => write(file, format_args!("{value:.1}")),
        CosValue::Real(value) => write(file, format_args!("{value}")),
        CosValue::String(string) => write_string(file, string),
        CosValue::Name(name) => write(file, format_args!("{name}")),
        CosValue::Array(array) => {
            file.push(b'[');
            for (index, item) in array.items().iter().enumerate() {
                if index > 0 {
                    file.push(b' ');
                }
                write_object(file, item);
            }
            file.push(b']');
        }
        CosValue::Dictionary(dictionary) => write_dictionary(file, dictionary),
        CosValue::Indirect(reference) => {
            let key = reference.key();
            write(file, format_args!("{} {} R", key.number, key.generation));
        }
    }
}

fn write_string(file: &mut Vec<u8>, string: &CosString) {
    if string.is_hexadecimal() {
        file.push(b'<');
        for byte in string.as_bytes() {
            write(file, format_args!("{byte:02X}"));
        }
        file.push(b'>');
        return;
    }
    file.push(b'(');
    for &byte in string.as_bytes() {
        match byte {
            b'(' | b')' | b'\\' => file.extend_from_slice(&[b'\\', byte]),
            // a reader turns a raw line end into LF
            b'\r' => file.extend_from_slice(b"\\r"),
            b'\n' => file.extend_from_slice(b"\\n"),
            _ => file.push(byte),
        }
    }
    file.push(b')');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_count_from_the_header_and_have_a_limit() {
        assert_eq!(checked_offset(120, 20, MAX_TABLE_OFFSET), Ok(100));
        for max in [MAX_TABLE_OFFSET, MAX_STREAM_OFFSET] {
            assert_eq!(checked_offset(max + 7, 7, max), Ok(max));
            assert_eq!(
                checked_offset(max + 8, 7, max),
                Err(UpdateError::OutOfRange("the offset"))
            );
        }
    }

    #[test]
    fn written_objects_read_back_the_same() {
        let mut inner = CosDictionary::new();
        inner.set_key(
            "A B#/\u{e4}",
            CosString::new(&b"a(b\\)\r\n\0\xff"[..], false),
        );
        inner.set_key("Hex", CosString::new(&b"\x00\xfe"[..], true));
        let items: Vec<CosObject> = vec![
            true.into(),
            (-5).into(),
            0.5.into(),
            (-2.0).into(),
            1e20.into(),
            CosObject::null(),
            inner.into(),
        ];
        let mut text = Vec::new();
        write_object(&mut text, &CosArray::new(items).into());
        assert_eq!(
            text,
            b"[true -5 0.5 -2.0 100000000000000000000.0 null \
              << /A#20B#23#2F#E4 (a\\(b\\\\\\)\\r\\n\0\xff) /Hex <00FE> >>]"
        );
    }
}
