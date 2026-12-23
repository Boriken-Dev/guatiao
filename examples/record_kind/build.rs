// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Renders `include/record_kind.h`: every kind table this crate declares,
//! as a C struct a library written in C can fill, and the records one lends.
//!
//! The same render as `greeter_kind`'s build script, whose documentation
//! states the pattern; this one adds the records a slot lends: the record
//! types, and `guatiao_records_Span`, the slice C passes, are named in
//! `cbindgen.toml` beside the tables.
//!
//! # Refreshing the committed copy
//!
//! ```text
//! GUATIAO_WRITE_HEADER=1 cargo build -p record_kind --features c-header
//! ```
//!
//! The render goes to `OUT_DIR` on every `c-header` build, and
//! `tests/header_is_current.rs` compares the committed file against it.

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

    // The expansion needs a nightly-only flag; this is the documented way
    // to have the stable compiler accept it, scoped to the render.
    // SAFETY: a build script is single-threaded at this point, and the
    // variables are read by the child cargo cbindgen spawns.
    unsafe {
        std::env::set_var("RUSTC_BOOTSTRAP", "1");
        std::env::set_var("CARGO_EXPAND_TARGET_DIR", out_dir.join("expand"));
    }

    let mut config = cbindgen::Config::from_file(crate_dir.join("cbindgen.toml"))
        .expect("cbindgen.toml is committed beside this script");
    // guatiao's own types, under the names `guatiao.h` gives them.
    let include = PathBuf::from(
        std::env::var("DEP_GUATIAO_INCLUDE").expect("guatiao says `links = \"guatiao\"`"),
    );
    let shipped = include.join("kind_rename.toml");
    println!("cargo::rerun-if-changed={}", shipped.display());
    let guatiao_names = cbindgen::Config::from_file(&shipped)
        .expect("guatiao ships its rename table beside guatiao.h");
    config.export.rename.extend(guatiao_names.export.rename);
    let generated = match cbindgen::generate_with_config(&crate_dir, config) {
        Ok(g) => g,
        Err(e) => {
            println!("cargo::warning=cbindgen could not render the kind header: {e}");
            return;
        }
    };

    let rendered = out_dir.join("record_kind.h");
    generated.write_to_file(&rendered);
    println!(
        "cargo::rustc-env=RECORD_KIND_GENERATED_HEADER={}",
        rendered.display()
    );
    if std::env::var_os("GUATIAO_WRITE_HEADER").is_some() {
        generated.write_to_file(crate_dir.join("include").join("record_kind.h"));
    }
}
