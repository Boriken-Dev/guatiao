// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The committed kind header is what this build rendered, and carries the
//! tables, their hashes and the records `next` lends.

#![cfg(feature = "c-header")]

use std::path::PathBuf;

use record_kind::{SpansVtable, SplitterVtable};

fn committed() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include/record_kind.h");
    std::fs::read_to_string(&path).expect("the kind header is committed")
}

#[test]
fn the_committed_header_is_what_this_build_rendered() {
    let rendered = std::fs::read_to_string(env!("RECORD_KIND_GENERATED_HEADER"))
        .expect("build.rs rendered the header into OUT_DIR");
    assert!(
        committed() == rendered,
        "the committed kind header is not what this build renders. Regenerate it:\n  \
         GUATIAO_WRITE_HEADER=1 cargo build -p record_kind --features c-header"
    );
}

#[test]
fn the_header_carries_the_tables_and_the_records_they_lend() {
    let header = committed();
    for (table, hash) in [
        ("spans_vtable", SpansVtable::FLOOR_HASH),
        ("splitter_vtable", SplitterVtable::FLOOR_HASH),
    ] {
        assert!(header.contains(&format!("#define {table}_FLOOR_HASH {hash}")));
    }
    assert!(header.contains("typedef struct span_raw span;"));
    assert!(header.contains(
        "typedef struct guatiao_records_Span {\n  /*\n   The first record, aligned for it; may be \
         null when `len` is 0.\n   */\n  span *ptr;"
    ));
    assert!(header.contains("struct guatiao_records_Span spans,"));
}
