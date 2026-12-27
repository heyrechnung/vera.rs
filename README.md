# vera_rs

PDF/A-Prüfung in Rust, portiert von [veraPDF](https://verapdf.org) 1.30.4. Unterstützt alle elf Stufen: 1A, 1B, 2A, 2B, 2U, 3A, 3B, 3U, 4, 4E und 4F. Läuft auch auf `wasm32-unknown-unknown` und greift weder auf Dateien noch auf das Netz zu.

## PDF prüfen

```rust
use vera_validation::{ValidationOptions, ValidationStatus, validate};

let result = validate(bytes, &ValidationOptions::default());
match &result.status {
    ValidationStatus::Compliant => println!("{} erfüllt", result.profile.flavour.id()),
    ValidationStatus::NotCompliant => {
        for check in result.failed_checks() {
            let id = &check.rule.id;
            println!("{} {}: {:?}, {}", id.clause, id.test_number, check.message, check.context);
        }
    }
    ValidationStatus::NotChecked(reason) => println!("nicht prüfbar: {reason:?}"),
}
```

Ohne Vorgabe gilt die Stufe aus den XMP-Metadaten, sonst 3B. `flavour` und `default_flavour` in `ValidationOptions` ändern das. `result.rules` enthält jede Regel des Profils mit der Zahl der bestandenen und fehlgeschlagenen Prüfungen. Sind beide null, kam im Dokument kein passendes Objekt vor.

Zeit und Speicher sind begrenzt, passend zur Dateigröße. Überschreitet eine Datei eine Grenze, ist das Ergebnis `NotChecked`. Eigene Grenzen setzt `ValidationOptions::open.limits` mit einem Wert vom Typ `vera_parser::Limits`.

## Eingebettete Dateien lesen und ersetzen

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

Die Änderung wird als inkrementelles Update angehängt, die vorhandenen Bytes bleiben gleich. Für das Änderungsdatum muss `modification_date` in `UpdateOptions` gesetzt sein, weil das Crate keine Uhr liest. Verschlüsselte Dokumente und solche mit beschädigter Xref-Tabelle geben einen Fehler.

## Entwickeln

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release --target wasm32-unknown-unknown -p vera-validation
```

## Lizenz

Der Port steht unter der [MPL-2.0](LICENSE). Das Original ist wahlweise unter GPLv3+ oder MPLv2+ lizenziert, Copyright (c) 2015-2026 veraPDF Consortium. Dieses Projekt gehört nicht zum veraPDF Consortium und wird nicht von ihm unterstützt.

| Teil | Lizenz | Hinweis |
|---|---|---|
| `vera-xmp`, aus dem XMP Core von Adobe | BSD-3-Clause | [LICENSE-ADOBE](crates/vera-xmp/LICENSE-ADOBE) |
| CMaps und Adobe Glyph List in `vera-font` | BSD-3-Clause | [NOTICE](crates/vera-font/NOTICE) |
| Profile in `vera-validation` | CC BY 4.0 | [NOTICE.txt](crates/vera-validation/profiles/NOTICE.txt) |

Wer ein Programm weitergibt, das diese Crates enthält, auch als WebAssembly-Modul, muss darin oder in der Dokumentation

- angeben, wo der Quelltext der verwendeten Fassung liegt, samt eigener Änderungen an den MPL-Dateien,
- die Hinweise aus der Tabelle wiedergeben,
- die Lizenzhinweise der übrigen Abhängigkeiten aus `Cargo.lock` beilegen.
