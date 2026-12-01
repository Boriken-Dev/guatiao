// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The program starts, which on Windows means the loader found
//! `myapp.dll` beside it and bound the one symbol it imports.

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

#[test]
fn the_program_runs_beside_the_application_library() {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_app_host"));
    // The loader finds `myapp.dll` on PATH: cargo 1.100 builds it in a folder of its own package.
    if let Some(library) = artifacts::library("myapp") {
        let mut dirs: Vec<std::path::PathBuf> =
            library.parent().map(Into::into).into_iter().collect();
        dirs.extend(
            std::env::var_os("PATH")
                .iter()
                .flat_map(std::env::split_paths),
        );
        command.env("PATH", std::env::join_paths(dirs).expect("a PATH"));
    }
    let out = command.output().expect("the program starts");
    assert!(
        out.status.success(),
        "exit {:?}: {} (on Windows `myapp.dll` must be built beside it: `cargo build --workspace`)",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    if cfg!(windows) {
        assert!(text.contains("myapp 1 from its library"), "{text}");
    } else {
        assert!(text.contains("guatiao from the crate"), "{text}");
    }
}
