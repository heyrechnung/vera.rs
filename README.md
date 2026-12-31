# vera.rs

PDF/A validation in Rust, without Java. vera.rs is a port of [veraPDF](https://verapdf.org) 1.30.4 and supports all eleven levels: 1A, 1B, 2A, 2B, 2U, 3A, 3B, 3U, 4, 4E and 4F. It also runs on `wasm32-unknown-unknown` and accesses neither files nor the network.

## Tested against veraPDF

| PDFs | PDF/A levels | Same result as veraPDF 1.30.4 (Java) |
|---|---|---|
| 3,712 | all 11 | 40,832 of 40,832 validations |

For each validation we compare the result, the checks per rule, the error locations and the messages. The PDFs come from the veraPDF corpus, the veraPDF regression tests, the ZUGFeRD corpus and the pdf-differences collection.

## Used in our products

vera.rs is developed by [heyrechnung](https://heyrechnung.de/en/) and used in:

- [Hey Craft](https://heyrechnung.de/en/hey-craft/): quotes, invoices and accounting for trades and freelancers
- [heyrechnung IDE](https://heyrechnung.de/en/tools/): opens, edits and validates XRechnung and ZUGFeRD invoices in the browser and on macOS
- [heyrechnung validator](https://heyrechnung.de/en/validator-sdk/): an SDK that validates e-invoices in the browser, in Node.js and on the command line

<a href="https://heyrechnung.de/en/tools/">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/ide-dark.webp">
    <img src="assets/ide-light.webp" alt="The heyrechnung IDE validates a ZUGFeRD invoice and lists the PDF/A-3b rules it passed">
  </picture>
</a>

## Validate a PDF

```rust
use vera_validation::{ValidationOptions, ValidationStatus, validate};

let result = validate(bytes, &ValidationOptions::default());
match &result.status {
    ValidationStatus::Compliant => println!("complies with {}", result.profile.flavour.id()),
    ValidationStatus::NotCompliant => {
        for check in result.failed_checks() {
            let id = &check.rule.id;
            println!("{} {}: {:?}, {}", id.clause, id.test_number, check.message, check.context);
        }
    }
    ValidationStatus::NotChecked(reason) => println!("not checked: {reason:?}"),
}
```

By default, the level comes from the XMP metadata, or is 3B if the metadata names none. `flavour` and `default_flavour` in `ValidationOptions` change that. `result.rules` contains every rule of the profile with the number of passed and failed checks. If both are zero, the document has no object that the rule applies to.

Time and memory are limited in proportion to the file size. If a file exceeds a limit, the result is `NotChecked`. To set your own limits, pass a `vera_parser::Limits` value in `ValidationOptions::open.limits`.

## Read and replace embedded files

```rust
use vera_parser::{Document, UpdateOptions};

let document = Document::open(bytes)?;
for file in document.embedded_files()? {
    if file.name.as_deref() == Some("factur-x.xml") {
        let xml = document.embedded_file_data(file.key)?;
        let new_pdf = document.replace_embedded_file(file.key, &change(xml), &options)?;
    }
}
```

The change is appended as an incremental update, and the existing bytes stay the same. To write a modification date, set `modification_date` in `UpdateOptions`, because the crate does not read a clock. Encrypted documents and documents with a damaged xref table return an error.

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release --target wasm32-unknown-unknown -p vera-validation
```

## License

The port is licensed under the [MPL-2.0](LICENSE), which also allows commercial use. The original is available under GPLv3+ or MPLv2+, Copyright (c) 2015-2026 veraPDF Consortium. This project is not part of the veraPDF Consortium and is not endorsed by it.

| Part | License | Notice |
|---|---|---|
| `vera-xmp`, from Adobe's XMP Core | BSD-3-Clause | [LICENSE-ADOBE](crates/vera-xmp/LICENSE-ADOBE) |
| CMaps and Adobe Glyph List in `vera-font` | BSD-3-Clause | [NOTICE](crates/vera-font/NOTICE) |
| Profiles in `vera-validation` | CC BY 4.0 | [NOTICE.txt](crates/vera-validation/profiles/NOTICE.txt) |

If you distribute a program that contains these crates, including as a WebAssembly module, the program or its documentation must

- say where to get the source code of the version you use, including your own changes to the MPL files,
- reproduce the notices listed in the table,
- include the license notices of the other dependencies in `Cargo.lock`.

The heyrechnung validator is a separate product with its own license. It is free for evaluation and development, and commercial licenses for production use are available on request: [hello@heyrechnung.de](mailto:hello@heyrechnung.de?subject=Validator%20SDK).
