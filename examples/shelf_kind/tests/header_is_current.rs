// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The committed kind header is what this build rendered, and carries
//! each table's word starting generation 1 and the hash it holds.

#![cfg(feature = "c-header")]

use std::path::PathBuf;

use shelf_kind::{BASKET_GENERATION_1, BasketVtable, SHELF_GENERATION_1, ShelfVtable};

fn committed() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("include/shelf_kind.h");
    std::fs::read_to_string(&path).expect("the kind header is committed")
}

#[test]
fn the_committed_header_is_what_this_build_rendered() {
    let rendered = std::fs::read_to_string(env!("SHELF_KIND_GENERATED_HEADER"))
        .expect("build.rs rendered the header into OUT_DIR");
    assert!(
        committed() == rendered,
        "the committed kind header is not what this build renders. Regenerate it:\n  \
         GUATIAO_WRITE_HEADER=1 cargo build -p shelf_kind --features c-header"
    );
}

#[test]
fn the_header_carries_each_generation_s_word_and_hash() {
    let header = committed();
    for (table, hash) in [
        ("shelf_vtable", ShelfVtable::FLOOR_HASH),
        ("basket_vtable", BasketVtable::FLOOR_HASH),
    ] {
        assert!(
            header.contains(&format!("#define {table}_FLOOR_HASH {hash}")),
            "{header}"
        );
    }
    for (name, hash) in [
        ("SHELF_GENERATION_1", SHELF_GENERATION_1),
        ("BASKET_GENERATION_1", BASKET_GENERATION_1),
    ] {
        assert!(
            header.contains(&format!("#define {name} {hash}")),
            "{header}"
        );
    }
    assert!(
        header.contains("  uintptr_t shelf_generation_1;\n"),
        "{header}"
    );
    assert!(
        header.contains("  uintptr_t basket_generation_1;\n"),
        "{header}"
    );
}
