// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::XmlError;
use super::chars::XmlVersion;
use super::document::{Attribute, Document, Element, Name, NodeId, NodeKind};
use crate::consts::NS_XML;
use crate::error::XmpError;
use crate::limits::XmpLimits;

const NS_XMLNS: &str = "http://www.w3.org/2000/xmlns/";

/// Limits of the JDK for secure processing. Exceeding one is an error there as well.
const MAX_ATTRIBUTES: usize = 10_000;
const MAX_NAME_LENGTH: usize = 1_000;

type Result<T> = std::result::Result<T, XmlError>;

/// The version and encoding in the XML declaration, or 1.0 without encoding if the declaration
/// is missing or malformed.
pub(super) fn declared_encoding(text: &str) -> (XmlVersion, Option<&str>) {
    let mut reader = Reader::new(text, &XmpLimits::default());
    match reader.read_xml_declaration() {
        Ok(encoding) => (reader.version, encoding),
        Err(_) => (XmlVersion::V1_0, None),
    }
}

pub(super) fn parse(text: &str, limits: &XmpLimits) -> Result<Document> {
    let mut reader = Reader::new(text, limits);
    reader.read_xml_declaration()?;
    reader.read_document()?;
    Ok(reader.document)
}

struct OpenElement<'a> {
    id: NodeId,
    qualified_name: &'a str,
    declared_prefixes: Vec<&'a str>,
}

struct RawAttribute<'a> {
    name: Name,
    qualified_name: &'a str,
    value: String,
}

struct Reader<'a> {
    text: &'a str,
    position: usize,
    version: XmlVersion,
    document: Document,
    max_depth: usize,
    open_elements: Vec<OpenElement<'a>>,
    names: HashMap<&'a str, Arc<str>>,
    /// Bindings per prefix, the innermost last. The empty prefix is the default namespace.
    namespaces: HashMap<&'a str, Vec<Option<Arc<str>>>>,
    xmlns: Arc<str>,
}

impl<'a> Reader<'a> {
    fn new(text: &'a str, limits: &XmpLimits) -> Self {
        Reader {
            text,
            position: 0,
            version: XmlVersion::V1_0,
            document: Document::new(limits.max_nodes),
            max_depth: limits.max_depth,
            open_elements: Vec::new(),
            names: HashMap::new(),
            namespaces: HashMap::from([("xml", vec![Some(Arc::from(NS_XML))])]),
            xmlns: Arc::from(NS_XMLNS),
        }
    }

    fn rest(&self) -> &'a str {
        self.text.get(self.position..).unwrap_or_default()
    }

    fn skip(&mut self, expected: &str) -> bool {
        let found = self.rest().starts_with(expected);
        if found {
            self.position += expected.len();
        }
        found
    }

    fn expect(&mut self, expected: &str) -> Result<()> {
        if self.skip(expected) {
            Ok(())
        } else {
            Err(XmlError::Malformed)
        }
    }

    fn skip_spaces(&mut self) -> bool {
        let rest = self.rest();
        let trimmed = rest.trim_start_matches(|c| self.version.is_space(c));
        self.position += rest.len() - trimmed.len();
        trimmed.len() < rest.len()
    }

    /// Reads up to the delimiter, skips it and checks the characters in between.
    fn read_until(&mut self, delimiter: &str) -> Result<&'a str> {
        let rest = self.rest();
        let (content, _) = rest.split_once(delimiter).ok_or(XmlError::Malformed)?;
        if !content.chars().all(|c| self.version.is_valid(c)) {
            return Err(XmlError::Malformed);
        }
        self.position += content.len() + delimiter.len();
        Ok(content)
    }

    fn read_xml_declaration(&mut self) -> Result<Option<&'a str>> {
        let after_name = self
            .rest()
            .strip_prefix("<?xml")
            .and_then(|rest| rest.chars().next());
        if !after_name.is_some_and(|c| c != ':' && !self.version.is_name(c)) {
            return Ok(None);
        }
        self.expect("<?xml")?;
        if !self.skip_spaces() {
            return Err(XmlError::Malformed);
        }
        self.version = match self.read_pseudo_attribute("version")? {
            "1.0" => XmlVersion::V1_0,
            "1.1" => XmlVersion::V1_1,
            _ => return Err(XmlError::Malformed),
        };
        let mut encoding = None;
        let mut has_space = self.skip_spaces();
        if has_space && self.rest().starts_with("encoding") {
            encoding = Some(self.read_pseudo_attribute("encoding")?);
            has_space = self.skip_spaces();
        }
        if has_space && self.rest().starts_with("standalone") {
            if !matches!(self.read_pseudo_attribute("standalone")?, "yes" | "no") {
                return Err(XmlError::Malformed);
            }
            self.skip_spaces();
        }
        self.expect("?>")?;
        Ok(encoding)
    }

    fn read_pseudo_attribute(&mut self, name: &str) -> Result<&'a str> {
        self.expect(name)?;
        self.skip_spaces();
        self.expect("=")?;
        self.skip_spaces();
        if self.skip("\"") {
            self.read_until("\"")
        } else {
            self.expect("'")?;
            self.read_until("'")
        }
    }

    fn read_document(&mut self) -> Result<()> {
        self.read_misc()?;
        self.expect("<")?;
        self.read_start_tag()?;
        while let Some(element) = self.open_elements.last() {
            let id = element.id;
            self.read_content(id)?;
        }
        self.read_misc()?;
        if self.rest().is_empty() {
            Ok(())
        } else {
            Err(XmlError::Malformed)
        }
    }

    /// Spaces, comments and processing instructions before and after the root element.
    fn read_misc(&mut self) -> Result<()> {
        loop {
            self.skip_spaces();
            if self.skip("<!--") {
                self.read_comment()?;
            } else if self.skip("<?") {
                self.read_processing_instruction(None)?;
            } else {
                return Ok(());
            }
        }
    }

    fn read_comment(&mut self) -> Result<()> {
        self.read_until("--")?;
        self.expect(">")
    }

    fn read_processing_instruction(&mut self, parent: Option<NodeId>) -> Result<()> {
        let version = self.version;
        let rest = self.rest();
        let is_start = |c| c == ':' || version.is_name_start(c);
        if !rest.starts_with(is_start) {
            return Err(XmlError::Malformed);
        }
        let end = rest
            .find(|c| c != ':' && !version.is_name(c))
            .unwrap_or(rest.len());
        let target = rest.get(..end).unwrap_or_default();
        if target.eq_ignore_ascii_case("xml") || is_too_long(target) {
            return Err(XmlError::Malformed);
        }
        self.position += end;
        let data = if self.skip("?>") {
            String::new()
        } else if self.skip_spaces() {
            let data = self.read_until("?>")?;
            self.normalize_line_ends(data)
        } else {
            return Err(XmlError::Malformed);
        };
        let target = target.to_owned();
        self.document
            .append(parent, NodeKind::ProcessingInstruction { target, data })?;
        Ok(())
    }

    fn normalize_line_ends(&self, text: &str) -> String {
        let mut normalized = String::with_capacity(text.len());
        self.push_normalized(&mut normalized, text, '\n');
        normalized
    }

    /// Appends text and replaces every line end with one character.
    fn push_normalized(&self, target: &mut String, text: &str, line_end: char) {
        let is_1_1 = self.version == XmlVersion::V1_1;
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\n' => target.push(line_end),
                '\r' => {
                    chars.next_if(|&next| next == '\n' || is_1_1 && next == '\u{85}');
                    target.push(line_end);
                }
                '\u{85}' | '\u{2028}' if is_1_1 => target.push(line_end),
                _ => target.push(c),
            }
        }
    }

    /// Reads the content of an element up to the next start tag or its own end tag.
    fn read_content(&mut self, parent: NodeId) -> Result<()> {
        let mut text = String::new();
        loop {
            let rest = self.rest();
            let end = rest.find(['<', '&']).ok_or(XmlError::Malformed)?;
            let literal = rest.get(..end).unwrap_or_default();
            if literal.contains("]]>") || !literal.chars().all(|c| self.version.is_valid(c)) {
                return Err(XmlError::Malformed);
            }
            self.push_normalized(&mut text, literal, '\n');
            self.position += end;
            if self.skip("&") {
                text.push(self.read_reference()?);
                continue;
            }
            // a comment is not part of the tree and does not split the text around it
            if self.skip("<!--") {
                self.read_comment()?;
                continue;
            }
            if !text.is_empty() {
                let text = std::mem::take(&mut text);
                self.document.append(Some(parent), NodeKind::Text(text))?;
            }
            if self.skip("<![CDATA[") {
                self.read_cdata()?;
                self.document.append(Some(parent), NodeKind::CData)?;
            } else if self.skip("<?") {
                self.read_processing_instruction(Some(parent))?;
            } else if self.skip("</") {
                return self.read_end_tag();
            } else {
                self.expect("<")?;
                return self.read_start_tag();
            }
        }
    }

    fn read_cdata(&mut self) -> Result<()> {
        if self.version == XmlVersion::V1_0 {
            self.read_until("]]>")?;
            return Ok(());
        }
        // For XML 1.1 the JDK continues its search for "]]>" after a mismatch at the
        // mismatched character, so it misses the end in "]]]>".
        let mut brackets = 0;
        for (index, c) in self.rest().char_indices() {
            match c {
                ']' if brackets < 2 => brackets += 1,
                ']' => brackets = 1,
                '>' if brackets == 2 => {
                    self.position += index + 1;
                    return Ok(());
                }
                _ if !self.version.is_valid(c) => return Err(XmlError::Malformed),
                _ => brackets = 0,
            }
        }
        Err(XmlError::Malformed)
    }

    /// Reads a reference after its '&'.
    fn read_reference(&mut self) -> Result<char> {
        let rest = self.rest();
        let (name, _) = rest.split_once(';').ok_or(XmlError::Malformed)?;
        self.position += name.len() + 1;
        let (digits, radix) = match name {
            "amp" => return Ok('&'),
            "lt" => return Ok('<'),
            "gt" => return Ok('>'),
            "quot" => return Ok('"'),
            "apos" => return Ok('\''),
            _ => match name.strip_prefix("#x") {
                Some(digits) => (digits, 16),
                None => (name.strip_prefix('#').ok_or(XmlError::Malformed)?, 10),
            },
        };
        if digits.is_empty() {
            return Err(XmlError::Malformed);
        }
        let mut code: u32 = 0;
        for c in digits.chars() {
            let digit = c.to_digit(radix).ok_or(XmlError::Malformed)?;
            code = code.saturating_mul(radix).saturating_add(digit);
        }
        char::from_u32(code)
            .filter(|&c| self.version.is_valid_reference(c))
            .ok_or(XmlError::Malformed)
    }

    fn read_end_tag(&mut self) -> Result<()> {
        let element = self.open_elements.pop().ok_or(XmlError::Malformed)?;
        self.expect(element.qualified_name)?;
        self.skip_spaces();
        self.expect(">")?;
        self.close_namespaces(&element.declared_prefixes);
        Ok(())
    }

    fn close_namespaces(&mut self, prefixes: &[&'a str]) {
        for prefix in prefixes {
            if let Some(bindings) = self.namespaces.get_mut(prefix) {
                bindings.pop();
            }
        }
    }

    /// Reads a start tag after its '<'.
    fn read_start_tag(&mut self) -> Result<()> {
        if self.open_elements.len() >= self.max_depth {
            return Err(XmlError::Refused(XmpError::Limit("XML nesting depth")));
        }
        let (name, qualified_name) = self.read_name()?;
        let mut attributes = Vec::new();
        let is_empty = loop {
            let has_space = self.skip_spaces();
            if self.skip(">") {
                break false;
            }
            if self.skip("/>") {
                break true;
            }
            if !has_space {
                return Err(XmlError::Malformed);
            }
            attributes.push(self.read_attribute()?);
            if attributes.len() > MAX_ATTRIBUTES {
                return Err(XmlError::Malformed);
            }
        };

        let mut declared_prefixes = Vec::new();
        for attribute in &attributes {
            if attribute.name.is_namespace_declaration() {
                declared_prefixes.push(self.declare_namespace(attribute)?);
            }
        }
        let namespace = match name.prefix() {
            Some("xmlns") => return Err(XmlError::Malformed),
            None | Some("") => self.namespace("").cloned(),
            Some(prefix) => Some(self.namespace(prefix).ok_or(XmlError::Malformed)?.clone()),
        };
        let attributes = self.resolve_attributes(attributes)?;

        let element = Element {
            name,
            namespace,
            attributes,
            children: Vec::new(),
        };
        let parent = self.open_elements.last().map(|parent| parent.id);
        let id = self.document.append(parent, NodeKind::Element(element))?;
        if is_empty {
            self.close_namespaces(&declared_prefixes);
        } else {
            self.open_elements.push(OpenElement {
                id,
                qualified_name,
                declared_prefixes,
            });
        }
        Ok(())
    }

    /// Reads a qualified name. XML 1.0 in the JDK accepts a name that starts with a colon,
    /// and such a name has an empty prefix.
    fn read_name(&mut self) -> Result<(Name, &'a str)> {
        let version = self.version;
        let rest = self.rest();
        let starts_with_colon = version == XmlVersion::V1_0 && rest.starts_with(':');
        if !starts_with_colon && !rest.starts_with(|c| version.is_name_start(c)) {
            return Err(XmlError::Malformed);
        }
        let name_end = |text: &str| text.find(|c| !version.is_name(c)).unwrap_or(text.len());
        let mut end = name_end(rest);
        let mut colon = None;
        if let Some(local) = rest.get(end..).and_then(|rest| rest.strip_prefix(':')) {
            colon = Some(end);
            let length = name_end(local);
            if !starts_with_colon && !local.starts_with(|c| version.is_name_start(c)) {
                return Err(XmlError::Malformed);
            }
            end += 1 + length;
        }
        let qualified_name = rest.get(..end).unwrap_or_default();
        self.position += end;
        let too_long = match qualified_name.split_once(':') {
            Some((prefix, local)) if !prefix.is_empty() => {
                is_too_long(prefix) || is_too_long(local)
            }
            _ => is_too_long(qualified_name),
        };
        if too_long {
            return Err(XmlError::Malformed);
        }
        let qualified = self
            .names
            .entry(qualified_name)
            .or_insert_with(|| Arc::from(qualified_name))
            .clone();
        Ok((Name { qualified, colon }, qualified_name))
    }

    fn read_attribute(&mut self) -> Result<RawAttribute<'a>> {
        let (name, qualified_name) = self.read_name()?;
        self.skip_spaces();
        self.expect("=")?;
        self.skip_spaces();
        let quote = if self.skip("\"") {
            '"'
        } else {
            self.expect("'")?;
            '\''
        };
        let mut value = String::new();
        loop {
            let rest = self.rest();
            let end = rest.find([quote, '<', '&']).ok_or(XmlError::Malformed)?;
            let literal = rest.get(..end).unwrap_or_default();
            if !literal.chars().all(|c| self.version.is_valid(c)) {
                return Err(XmlError::Malformed);
            }
            let start = value.len();
            self.push_normalized(&mut value, literal, ' ');
            if value.get(start..).is_some_and(|added| added.contains('\t')) {
                let added = value.split_off(start).replace('\t', " ");
                value.push_str(&added);
            }
            self.position += end;
            if self.skip("&") {
                value.push(self.read_reference()?);
            } else if self.skip("<") {
                return Err(XmlError::Malformed);
            } else {
                self.position += quote.len_utf8();
                return Ok(RawAttribute {
                    name,
                    qualified_name,
                    value,
                });
            }
        }
    }

    fn namespace(&self, prefix: &str) -> Option<&Arc<str>> {
        self.namespaces.get(prefix)?.last()?.as_ref()
    }

    fn declare_namespace(&mut self, attribute: &RawAttribute<'a>) -> Result<&'a str> {
        let uri = attribute.value.as_str();
        let prefix = attribute
            .qualified_name
            .strip_prefix("xmlns:")
            .unwrap_or_default();
        let is_valid = uri != NS_XMLNS
            && prefix != "xmlns"
            && (uri == NS_XML) == (prefix == "xml")
            && (!uri.is_empty() || prefix.is_empty() || self.version == XmlVersion::V1_1);
        if !is_valid {
            return Err(XmlError::Malformed);
        }
        let binding = Some(uri).filter(|uri| !uri.is_empty()).map(Arc::from);
        self.namespaces.entry(prefix).or_default().push(binding);
        Ok(prefix)
    }

    /// Binds prefixes to namespaces, rejects duplicates and sorts by qualified name.
    fn resolve_attributes(&self, attributes: Vec<RawAttribute<'a>>) -> Result<Vec<Attribute>> {
        let mut qualified_names = HashSet::with_capacity(attributes.len());
        let mut expanded_names = HashSet::with_capacity(attributes.len());
        for attribute in &attributes {
            if !qualified_names.insert(attribute.qualified_name) {
                return Err(XmlError::Malformed);
            }
            if let Some(prefix) = attribute.name.prefix().filter(|prefix| !prefix.is_empty())
                && prefix != "xmlns"
            {
                let namespace = self.namespace(prefix).ok_or(XmlError::Malformed)?;
                if !expanded_names.insert((namespace, attribute.name.local())) {
                    return Err(XmlError::Malformed);
                }
            }
        }
        let mut resolved: Vec<Attribute> = attributes
            .into_iter()
            .map(|attribute| {
                let namespace = if attribute.name.is_namespace_declaration() {
                    Some(self.xmlns.clone())
                } else {
                    match attribute.name.prefix() {
                        None | Some("") => None,
                        Some(prefix) => self.namespace(prefix).cloned(),
                    }
                };
                Attribute {
                    name: attribute.name,
                    namespace,
                    value: attribute.value,
                }
            })
            .collect();
        // Java compares UTF-16 code units
        resolved.sort_by(|a, b| {
            a.name
                .qualified
                .encode_utf16()
                .cmp(b.name.qualified.encode_utf16())
        });
        Ok(resolved)
    }
}

fn is_too_long(name: &str) -> bool {
    name.len() > MAX_NAME_LENGTH && name.encode_utf16().count() > MAX_NAME_LENGTH
}
