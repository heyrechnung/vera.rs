// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-validation v1.30.4: validation-model GFModelParser.java

use std::rc::Rc;
use std::sync::Arc;

use vera_parser::cos::{CosObject, FilterFlags};
use vera_parser::limits::Memory;
use vera_parser::source::{ByteSource, SourceKind};
use vera_parser::{Document, Error, OpenOptions, Result};
use vera_xmp::NamespaceRegistry;

use crate::Flavour;
use crate::model::{
    CosDocument, EmbeddingDepth, ModelError, ModelResult, Object, ValidationContext, read_metadata,
    xmp_error,
};
use crate::pd::document::PdDocument;
use crate::profile::Profile;
use crate::validator::{
    self, NotCheckedReason, ValidationResult, ValidationStatus, ValidatorConfig,
};

/// An opened document that can be validated once.
pub struct ModelParser {
    document: Document,
    pd_document: PdDocument,
    /// The metadata of the catalog registers its namespaces before the
    /// validation starts.
    namespaces: NamespaceRegistry,
    detected_flavour: Option<Flavour>,
    embedding_depth: EmbeddingDepth,
}

impl ModelParser {
    pub fn open(bytes: impl Into<Arc<[u8]>>, options: &OpenOptions) -> Result<Self> {
        let source = ByteSource::new(bytes.into(), SourceKind::File);
        Self::open_source(source, options)
    }

    pub fn open_source(source: ByteSource, options: &OpenOptions) -> Result<Self> {
        Self::new(Document::open_source(source, options)?)
    }

    fn new(document: Document) -> Result<Self> {
        let pd_document = PdDocument::new(document.trailer().root(), document.budget())?;
        for (key, object) in pd_document.changed_objects() {
            document.replace_object(*key, object.clone());
        }
        let mut namespaces = NamespaceRegistry::default();
        let detected_flavour = detect_flavour(
            &pd_document,
            &mut namespaces,
            &Memory::new(document.budget()),
        )?;
        match document.error() {
            Some(error) => Err(error),
            None => Ok(ModelParser {
                document,
                pd_document,
                namespaces,
                detected_flavour,
                embedding_depth: EmbeddingDepth::default(),
            }),
        }
    }

    /// The flavour that the metadata claims.
    pub fn detected_flavour(&self) -> Option<Flavour> {
        self.detected_flavour
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    /// The root of the object model and the state it needs.
    pub fn into_model(self, flavour: Flavour) -> Result<(Object, ValidationContext)> {
        let mut context = ValidationContext::new(
            flavour,
            self.document,
            Rc::new(self.pd_document),
            self.namespaces,
            self.embedding_depth,
        );
        let root = CosDocument::new(&mut context)?;
        Ok((Rc::new(root), context))
    }

    pub fn validate(self, flavour: Flavour, config: &ValidatorConfig) -> ValidationResult {
        let profile = Profile::for_flavour(flavour);
        let document = self.document.clone();
        let result = self.into_model(flavour).and_then(|(root, mut context)| {
            validator::validate(profile, root, &mut context, config, document.budget())
        });
        match (document.error(), result) {
            (Some(error), _) | (None, Err(error)) => ValidationResult::failed(profile, error),
            (None, Ok(result)) => result,
        }
    }
}

fn detect_flavour(
    document: &PdDocument,
    namespaces: &mut NamespaceRegistry,
    memory: &Memory,
) -> Result<Option<Flavour>> {
    let Some(metadata) = document.catalog().metadata() else {
        return Ok(None);
    };
    let Some(metadata) = read_metadata(&metadata, namespaces, memory)? else {
        return Ok(None);
    };
    let part = metadata.pdfa_identification_part_text();
    let conformance = metadata.pdfa_identification_conformance();
    match part.and_then(|part| Ok((part, conformance?))) {
        Ok((part, conformance)) => Ok(Flavour::from_identification(part, conformance)),
        Err(error) => xmp_error(error),
    }
}

/// Whether the decoded stream is a PDF that claims one of the flavours and
/// complies with it (`GFEmbeddedFile`).
pub(crate) fn embedded_file_complies(
    stream: &CosObject,
    flavours: &[Flavour],
    depth: EmbeddingDepth,
) -> ModelResult<bool> {
    let parser = match open_embedded_file(stream, depth) {
        Ok(Some(parser)) => parser,
        Ok(None) => return Ok(false),
        Err(error) if error.is_io() => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let Some(flavour) = parser.detected_flavour.filter(|f| flavours.contains(f)) else {
        return Ok(false);
    };
    let config = ValidatorConfig {
        max_failures: Some(1),
        show_error_messages: false,
        ..ValidatorConfig::default()
    };
    let result = parser.validate(flavour, &config);
    match result.status {
        ValidationStatus::Compliant => Ok(true),
        ValidationStatus::NotChecked(NotCheckedReason::Unsupported(reason)) => {
            Err(ModelError::Unsupported(reason))
        }
        ValidationStatus::NotChecked(NotCheckedReason::Failed(error @ Error::Limit(_))) => {
            Err(error.into())
        }
        ValidationStatus::NotCompliant | ValidationStatus::NotChecked(_) => Ok(false),
    }
}

fn open_embedded_file(stream: &CosObject, depth: EmbeddingDepth) -> Result<Option<ModelParser>> {
    let Some(mut data) = stream.data(FilterFlags::Decode)? else {
        return Ok(None);
    };
    let direct = stream.direct_base();
    let budget = direct.as_stream().map(|stream| stream.budget().clone());
    let source = ByteSource::from_stream(data.as_mut(), &budget.unwrap_or_default())?;
    let mut parser = ModelParser::new(Document::open_embedded(source)?)?;
    parser.embedding_depth = depth;
    Ok(Some(parser))
}
