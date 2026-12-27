// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Converts the CMap files in `data/cmap` into compressed tables.
//!
//! `src/cmap/predefined.rs` reads the tables and describes their format. The
//! files are parsed here without a PostScript interpreter, so anything that
//! differs from their common structure is an error.

use std::{collections::HashMap, env, error::Error, fs, path::Path, path::PathBuf};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// CMaps that map mostly the same characters as another one in a different
/// encoding: name, similar CMap and how to convert a code to that one.
const SIMILAR_CMAPS: [(&str, &str, CodeConversion); 8] = [
    ("GBKp-EUC-H", "GBK-EUC-H", CodeConversion::None),
    ("GBTpc-EUC-H", "GBT-EUC-H", CodeConversion::None),
    ("UniCNS-UCS2-H", "UniCNS-UTF16-H", CodeConversion::None),
    ("UniGB-UCS2-H", "UniGB-UTF16-H", CodeConversion::None),
    (
        "UniGB-UTF32-H",
        "UniGB-UTF16-H",
        CodeConversion::Utf32ToUtf16,
    ),
    ("UniGB-UTF8-H", "UniGB-UTF16-H", CodeConversion::Utf8ToUtf16),
    ("UniJIS-UCS2-H", "UniJIS-UTF16-H", CodeConversion::None),
    ("UniKS-UCS2-H", "UniKS-UTF16-H", CodeConversion::None),
];

mod code_conversion {
    include!("src/cmap/code_conversion.rs");
}
use code_conversion::CodeConversion;

fn main() -> Result<()> {
    println!("cargo::rerun-if-changed=data/cmap");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/cmap/code_conversion.rs");
    let source = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join("data/cmap");
    let out = PathBuf::from(env::var("OUT_DIR")?);

    let mut names = Vec::new();
    for entry in fs::read_dir(&source)? {
        let name = entry?.file_name();
        names.push(name.into_string().map_err(|_| "CMap name is not UTF-8")?);
    }
    names.sort();

    let mut table = format!("static CMAPS: [PredefinedCMap; {}] = [\n", names.len());
    for name in &names {
        let read = |name: &str| {
            read_source(&source.join(name), name).map_err(|error| format!("{name}: {error}"))
        };
        let similar = SIMILAR_CMAPS.iter().find(|entry| entry.0 == name.as_str());
        let similar = similar
            .map(|&(_, other, conversion)| {
                Ok::<_, String>(SimilarCMap {
                    name: other,
                    conversion,
                    cids: read(other)?.cid_by_code()?,
                })
            })
            .transpose()?;
        let encoded = read(name)?
            .encode(similar.as_ref())
            .map_err(|error| format!("{name}: {error}"))?;
        let compressed = miniz_oxide::deflate::compress_to_vec(&encoded, 10);
        fs::write(out.join(format!("{name}.deflate")), compressed)?;
        table.push_str(&format!(
            "    PredefinedCMap::new({name:?}, {}, include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{name}.deflate\"))),\n",
            encoded.len()
        ));
    }
    table.push_str("];\n");
    fs::write(out.join("cmaps.rs"), table)?;
    Ok(())
}

fn read_source(path: &Path, name: &str) -> Result<Source> {
    let text = fs::read_to_string(path)?;
    let tokens = tokenize(&text)?;
    let mut cmap = Source::default();
    let mut index = 0;
    while let Some(&token) = tokens.get(index) {
        let position = index;
        let before = |distance: usize| {
            position
                .checked_sub(distance)
                .and_then(|index| tokens.get(index))
                .copied()
                .ok_or("Operand is missing")
        };
        index += 1;
        if token == "usecmap" {
            if !cmap.used.is_empty() {
                return Err("More than one usecmap".into());
            }
            cmap.used = before(1)?.trim_start_matches('/').to_owned();
        } else if token == "def" {
            let value = before(1)?;
            match before(2)? {
                "/Registry" => cmap.registry = string(value)?,
                "/Ordering" => cmap.ordering = string(value)?,
                "/Supplement" => cmap.supplement = value.parse()?,
                "/WMode" => cmap.w_mode = value.parse()?,
                "/CMapName" if value.strip_prefix('/') != Some(name) => {
                    return Err("File name differs from CMap name".into());
                }
                _ => {}
            }
        } else if let Some(kind) = token
            .strip_prefix("begin")
            .filter(|kind| kind.contains("range") || kind.contains("char"))
        {
            let count: usize = before(1)?.parse()?;
            let width = if kind.ends_with("range") && kind != "codespacerange" {
                3
            } else {
                2
            };
            let list = tokens.get(index..).unwrap_or_default();
            let end = list
                .iter()
                .position(|token| token.strip_prefix("end") == Some(kind))
                .ok_or("List does not end")?;
            // Adobe-Japan1-UCS2 has one entry more than announced, the
            // original ignores it
            let entries = list[..end]
                .get(..count * width)
                .ok_or("List is too short")?;
            for entry in entries.chunks(width) {
                cmap.add(kind, entry)?;
            }
            index += end + 1;
        }
    }
    if !cmap.used.is_empty() && cmap.has_ordered_entries() {
        return Err("Order of entries and usecmap matters".into());
    }
    Ok(cmap)
}

/// Splits a file into tokens and leaves out comments.
fn tokenize(text: &str) -> Result<Vec<&str>> {
    let mut tokens = Vec::new();
    for line in text.lines() {
        let mut rest = line.split('%').next().unwrap_or_default().trim();
        while let Some(first) = rest.chars().next() {
            let end = match first {
                '<' => rest.find('>').ok_or("Unterminated string")? + 1,
                '(' => rest.find(')').ok_or("Unterminated string")? + 1,
                _ => rest[1..]
                    .find(|c: char| c.is_whitespace() || "<([/".contains(c))
                    .map_or(rest.len(), |end| end + 1),
            };
            tokens.push(&rest[..end]);
            rest = rest[end..].trim_start();
        }
    }
    Ok(tokens)
}

fn string(token: &str) -> Result<String> {
    let text = token
        .strip_prefix('(')
        .and_then(|token| token.strip_suffix(')'))
        .ok_or("Not a string")?;
    Ok(text.to_owned())
}

fn hex(token: &str) -> Result<Vec<u8>> {
    let digits = token
        .strip_prefix('<')
        .and_then(|token| token.strip_suffix('>'))
        .filter(|digits| !digits.is_empty() && digits.len() % 2 == 0)
        .ok_or("Not a hexadecimal string")?;
    (0..digits.len())
        .step_by(2)
        .map(|start| Ok(u8::from_str_radix(&digits[start..start + 2], 16)?))
        .collect()
}

/// The original casts codes to `int`, so codes of four bytes can be negative.
fn code(token: &str) -> Result<i64> {
    let digits = hex(token)?;
    let mut bytes = [0; 4];
    let start = bytes
        .len()
        .checked_sub(digits.len())
        .ok_or("Code is too long")?;
    bytes[start..].copy_from_slice(&digits);
    Ok(i32::from_be_bytes(bytes).into())
}

#[derive(Default)]
struct Source {
    used: String,
    registry: String,
    ordering: String,
    supplement: i64,
    w_mode: i64,
    code_spaces: Vec<(Vec<u8>, Vec<u8>)>,
    not_def_ranges: Vec<(i64, i64, i64)>,
    cid_ranges: Vec<(i64, i64, i64)>,
    unicode_chars: Vec<(i64, i64, Vec<u8>)>,
    unicode_ranges: Vec<(i64, i64, Vec<u8>)>,
}

impl Source {
    fn add(&mut self, kind: &str, entry: &[&str]) -> Result<()> {
        match (kind, entry) {
            ("codespacerange", [begin, end]) => self.code_spaces.push((hex(begin)?, hex(end)?)),
            ("notdefrange", [start, end, cid]) => {
                self.not_def_ranges
                    .push((code(start)?, code(end)?, cid.parse()?));
            }
            ("cidrange", [start, end, cid]) => {
                self.cid_ranges
                    .push((code(start)?, code(end)?, cid.parse()?));
            }
            ("cidchar", [char, cid]) => {
                self.cid_ranges
                    .push((code(char)?, code(char)?, cid.parse()?));
            }
            ("bfchar", [char, text]) => {
                self.unicode_chars
                    .push((code(char)?, code(char)?, hex(text)?));
            }
            ("bfrange", [start, end, text]) => {
                if hex(start)?.split_last().map(|(_, high)| high.to_vec())
                    != hex(end)?.split_last().map(|(_, high)| high.to_vec())
                {
                    return Err("bfrange has more than 256 codes".into());
                }
                self.unicode_ranges
                    .push((code(start)?, code(end)?, hex(text)?));
            }
            _ => return Err(format!("Unknown list {kind}").into()),
        }
        Ok(())
    }

    /// Entries that come before those of the used CMap only if they are in
    /// front of `usecmap`.
    fn has_ordered_entries(&self) -> bool {
        !self.code_spaces.is_empty()
            || !self.not_def_ranges.is_empty()
            || !self.unicode_chars.is_empty()
    }

    fn cid_by_code(&self) -> std::result::Result<HashMap<i64, i64>, String> {
        if !self.used.is_empty() {
            return Err("A similar CMap must not contain usecmap".into());
        }
        let ranges = self.cid_ranges.iter();
        Ok(ranges
            .flat_map(|&(start, end, cid)| {
                (start..=end).map(move |code| (code, cid + code - start))
            })
            .collect())
    }

    fn encode(&self, similar: Option<&SimilarCMap>) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        for text in [&self.used, &self.registry, &self.ordering] {
            write_bytes(&mut out, text.as_bytes());
        }
        write_signed(&mut out, self.supplement);
        write_signed(&mut out, self.w_mode);
        write_number(&mut out, self.code_spaces.len() as u64);
        for (begin, end) in &self.code_spaces {
            write_bytes(&mut out, begin);
            write_bytes(&mut out, end);
        }
        write_codes(&mut out, &self.not_def_ranges);
        write_values(&mut out, &self.not_def_ranges, |_| None)?;
        write_bytes(
            &mut out,
            similar.map_or("", |similar| similar.name).as_bytes(),
        );
        if let Some(similar) = similar {
            out.push(similar.conversion as u8);
        }
        write_codes(&mut out, &self.cid_ranges);
        write_values(&mut out, &self.cid_ranges, |code| {
            similar.and_then(|similar| similar.cid(code))
        })?;
        for ranges in [&self.unicode_chars, &self.unicode_ranges] {
            write_codes(&mut out, ranges);
            for (_, _, text) in ranges {
                write_number(&mut out, text.len() as u64);
            }
            let short: Vec<_> = ranges
                .iter()
                .filter_map(|(start, end, text)| {
                    let text: [u8; 2] = text.as_slice().try_into().ok()?;
                    Some((*start, *end, u16::from_be_bytes(text).into()))
                })
                .collect();
            write_values(&mut out, &short, |_| None)?;
            for (_, _, text) in ranges.iter().filter(|(_, _, text)| text.len() != 2) {
                out.extend(text);
            }
        }
        Ok(out)
    }
}

struct SimilarCMap {
    name: &'static str,
    conversion: CodeConversion,
    cids: HashMap<i64, i64>,
}

impl SimilarCMap {
    fn cid(&self, code: i64) -> Option<i64> {
        let code = self.conversion.convert(code as i32)?;
        self.cids.get(&code.into()).copied()
    }
}

/// Writes the number of ranges, their starts and their lengths.
fn write_codes<T>(out: &mut Vec<u8>, ranges: &[(i64, i64, T)]) {
    write_number(out, ranges.len() as u64);
    let mut expected = 0;
    for (start, end, _) in ranges {
        write_signed(out, start - expected);
        expected = end + 1;
    }
    for (start, end, _) in ranges {
        write_signed(out, end - start);
    }
}

/// Writes the differences between the values and what is expected: `similar`
/// for the first code, or else the value behind the previous range.
fn write_values(
    out: &mut Vec<u8>,
    ranges: &[(i64, i64, i64)],
    similar: impl Fn(i64) -> Option<i64>,
) -> Result<()> {
    let mut following = 0u16;
    let mut differences = Vec::new();
    for &(start, end, value) in ranges {
        let expected = similar(start).map_or(following, |value| value as u16);
        let difference = u16::try_from(value)?.wrapping_sub(expected) as i16;
        differences.push((difference << 1 ^ difference >> 15) as u16);
        following = (value + end - start + 1) as u16;
    }
    out.extend(differences.iter().map(|difference| *difference as u8));
    out.extend(differences.iter().map(|difference| (difference >> 8) as u8));
    Ok(())
}

fn write_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    write_number(out, bytes.len() as u64);
    out.extend(bytes);
}

fn write_signed(out: &mut Vec<u8>, number: i64) {
    write_number(out, (number << 1 ^ number >> 63) as u64);
}

/// LEB128
fn write_number(out: &mut Vec<u8>, mut number: u64) {
    while number >= 0x80 {
        out.push(number as u8 | 0x80);
        number >>= 7;
    }
    out.push(number as u8);
}
