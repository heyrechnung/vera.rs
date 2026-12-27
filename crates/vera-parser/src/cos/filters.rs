// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
// Ported from veraPDF-parser v1.30.4: org/verapdf/cos/COSFilters.java

use super::{CosDictionary, CosObject, CosType, Name};
use crate::{Error, Result};

/// One entry of `Filter` with its parameters, `COSFilterRegistry` decides what
/// to do with it.
#[derive(Debug, Clone, Default)]
pub struct DecodeStep {
    /// `None` where an array item is not a name, an unknown filter for Java.
    pub name: Option<Name>,
    pub params: CosDictionary,
}

/// The value of `Filter`.
#[derive(Debug, Clone, Default)]
pub struct CosFilters {
    names: Vec<Option<Name>>,
}

impl CosFilters {
    pub fn new(filter: &CosObject) -> Self {
        let filter = filter.resolved();
        let names = if let Some(array) = filter.as_array() {
            array.items().iter().map(CosObject::name).collect()
        } else {
            filter.as_name().cloned().map(Some).into_iter().collect()
        };
        CosFilters { names }
    }

    /// `getFilters()`: `None` where an array item is not a name.
    pub fn names(&self) -> &[Option<Name>] {
        &self.names
    }

    /// `getInputStream`: the filters in the order they are applied. Fails
    /// with an I/O error if `DecodeParms` does not fit the filters.
    pub fn decode_steps(&self, params: &CosObject) -> Result<Vec<DecodeStep>> {
        let params = params.resolved();
        let mut dictionaries = if let Some(array) = params.as_array() {
            array
                .items()
                .iter()
                .map(decode_params)
                .collect::<Result<Vec<_>>>()?
        } else if params.direct_type() == CosType::Dictionary {
            params.as_dictionary().cloned().into_iter().collect()
        } else {
            vec![CosDictionary::new(); self.names.len()]
        };
        if self.names.is_empty() {
            dictionaries.clear();
        } else if dictionaries.len() != self.names.len() {
            return Err(Error::io(
                "Amount of DecodeParams dictionaries and amount of decode filters in COSStream \
                 are not equal.",
            ));
        }
        let steps = self.names.iter().cloned().zip(dictionaries);
        Ok(steps
            .map(|(name, params)| DecodeStep { name, params })
            .collect())
    }
}

fn decode_params(item: &CosObject) -> Result<CosDictionary> {
    if item.is_empty() {
        return Ok(CosDictionary::new());
    }
    let item = item.resolved();
    match (item.direct_type(), item.as_dictionary()) {
        (CosType::Null, _) => Ok(CosDictionary::new()),
        (CosType::Dictionary, Some(dictionary)) => Ok(dictionary.clone()),
        _ => Err(Error::io(
            "DecodeParams shall be a dictionary or array of dictionaries.",
        )),
    }
}
