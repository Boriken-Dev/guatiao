// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The committed kind description, `include/record_kind.kinds.json`, is
//! what this build describes, and says why only Rust and C carry it:
//!
//! ```text
//! GUATIAO_WRITE_HEADER=1 cargo test -p record_kind --test description_is_current
//! ```

use std::path::PathBuf;

use guatiao::Alloc;
use guatiao::library::kind::{KindDescription, kind_document};
use guatiao_serde::Presentation;
use guatiao_serde::text::json;

fn rendered() -> String {
    let document = kind_document(record_kind::KINDS);
    let value = json::from_str(&document, Alloc::rust(), Presentation::new())
        .expect("a kind's description is JSON");
    let mut text = json::to_string_pretty(&value, Presentation::new()).expect("written");
    text.push('\n');
    text
}

#[test]
fn the_committed_description_is_what_this_build_describes() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include/record_kind.kinds.json");
    let fresh = rendered();
    if std::env::var_os("GUATIAO_WRITE_HEADER").is_some() {
        std::fs::write(&path, &fresh).expect("the description is written beside the header");
    }
    let committed = std::fs::read_to_string(&path).expect("the kind description is committed");
    assert!(
        committed == fresh,
        "the committed kind description is not what this build describes. Regenerate it:\n  \
         GUATIAO_WRITE_HEADER=1 cargo test -p record_kind --test description_is_current"
    );
    assert!(committed.contains("\"record\": \"Span\""), "{committed}");
}

#[test]
fn both_kinds_say_only_rust_and_c_carry_them() {
    let kinds = KindDescription::document_json(&kind_document(record_kind::KINDS))
        .expect("its own document");
    let why = |name: &str| {
        kinds
            .iter()
            .find(|k| k.name() == name)
            .and_then(KindDescription::only_rust_and_c)
            .map(str::to_owned)
    };
    assert_eq!(
        why("spans").as_deref(),
        Some("slot `next` takes records (`Span`), which only Rust and C carry")
    );
    assert_eq!(
        why("splitter").as_deref(),
        Some(
            "`splitter` opens a `spans`: slot `next` takes records (`Span`), which only Rust \
             and C carry"
        )
    );
}
