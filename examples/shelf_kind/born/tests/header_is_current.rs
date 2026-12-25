// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The committed kind header is what this build rendered: the tables as
//! they were born, with no generation words.

#![cfg(feature = "c-header")]

use std::path::PathBuf;

#[test]
fn the_committed_header_is_what_this_build_rendered() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include/shelf_kind.h");
    let committed = std::fs::read_to_string(&path).expect("the kind header is committed");
    let rendered = std::fs::read_to_string(env!("SHELF_KIND_GENERATED_HEADER"))
        .expect("build.rs rendered the header into OUT_DIR");
    assert!(
        committed == rendered,
        "the committed kind header is not what this build renders. Regenerate it:\n  \
         GUATIAO_WRITE_HEADER=1 cargo build -p shelf_kind_born --features c-header"
    );
    assert!(!committed.contains("GENERATION"), "{committed}");
}
