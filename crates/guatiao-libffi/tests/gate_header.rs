// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The committed `include/guatiao_gate.h` is what this build renders.

#![cfg(all(feature = "gate", feature = "c-header"))]

#[test]
fn the_committed_header_is_what_this_build_rendered() {
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let committed = std::fs::read_to_string(manifest.join("include/guatiao_gate.h"))
        .expect("the header is committed");
    let fresh = std::fs::read_to_string(env!("GUATIAO_GATE_GENERATED_HEADER"))
        .expect("build.rs rendered one");
    assert!(
        committed == fresh,
        "the committed header is not what this build renders. Regenerate it:\n  \
         GUATIAO_WRITE_HEADER=1 cargo build -p guatiao-libffi --features gate,c-header"
    );
}
