// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Copyright (c) 2015-2026, veraPDF Consortium <info@verapdf.org>
//! Turns the profiles in `profiles/` and the type table in `data/model.tsv`
//! into static Rust data.

#[path = "build/expression.rs"]
mod expression;
#[path = "build/model.rs"]
mod model;
#[path = "build/profile.rs"]
mod profile;

use std::path::{Path, PathBuf};
use std::{env, fs};

const FLAVOURS: [&str; 11] = [
    "1A", "1B", "2A", "2B", "2U", "3A", "3B", "3U", "4", "4E", "4F",
];

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=build");
    println!("cargo::rerun-if-changed=profiles");
    println!("cargo::rerun-if-changed=data/model.tsv");

    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));

    let mut types = model::read(&read_file(&root.join("data/model.tsv")));
    let mut writer = profile::ProfileWriter::default();
    for flavour in FLAVOURS {
        let source = read_file(&root.join(format!("profiles/PDFA-{flavour}.xml")));
        writer.add(&source, &mut types);
    }
    fs::write(out.join("profiles.rs"), writer.finish()).expect("write profiles.rs");
    fs::write(out.join("model_types.rs"), types.to_rust()).expect("write model_types.rs");
}

fn read_file(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}
