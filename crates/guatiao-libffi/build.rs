// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Renders `include/guatiao_gate.h`, the gate's C surface, with `c-header`
//! on:
//!
//! ```text
//! GUATIAO_WRITE_HEADER=1 cargo build -p guatiao-libffi --features gate,c-header
//! ```
//!
//! writes the committed copy as well; `tests/gate_header.rs` compares the
//! two.

fn main() {
    println!("cargo::rerun-if-changed=src");
    println!("cargo::rerun-if-changed=cbindgen.toml");
    println!("cargo::rerun-if-changed=Cargo.toml");
    println!("cargo::rerun-if-env-changed=GUATIAO_WRITE_HEADER");

    #[cfg(feature = "c-header")]
    render();
}

#[cfg(feature = "c-header")]
fn render() {
    use std::path::PathBuf;

    let crate_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets this"));
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets this"));
    let config = cbindgen::Config::from_file(crate_dir.join("cbindgen.toml"))
        .expect("cbindgen.toml is committed beside this script");
    let generated = match cbindgen::generate_with_config(&crate_dir, config) {
        Ok(g) => g,
        // The comparison test is what goes red.
        Err(e) => {
            println!("cargo::warning=cbindgen could not render the gate header: {e}");
            return;
        }
    };
    let rendered = out_dir.join("guatiao_gate.h");
    generated.write_to_file(&rendered);
    println!(
        "cargo::rustc-env=GUATIAO_GATE_GENERATED_HEADER={}",
        rendered.display()
    );
    if std::env::var_os("GUATIAO_WRITE_HEADER").is_some() {
        generated.write_to_file(crate_dir.join("include").join("guatiao_gate.h"));
    }
}
