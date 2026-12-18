// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A cdylib that links this crate's rlib and writes its own C entry
//! (`guatiao::providers!`) links when the crate is built without `entry`,
//! and the library file with `entry` carries the entry itself. The
//! workspace's `--all-features` build turns `entry` on for every member, so
//! the build here is of that one package alone.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Builds `package` alone in a target directory of its own; true when it
/// linked.
fn builds(package: &str, features: &[&str], target: &str) -> bool {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut cmd = Command::new(env!("CARGO"));
    cmd.args(["build", "--offline", "--quiet", "-p", package])
        .arg("--manifest-path")
        .arg(root.join("Cargo.toml"))
        .env(
            "CARGO_TARGET_DIR",
            PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(target),
        );
    for f in features {
        cmd.args(["--features", f]);
    }
    cmd.status().expect("cargo runs").success()
}

#[test]
fn a_provider_library_beside_the_rlib_links() {
    assert!(builds("remote_entry_link", &[], "entry_link_off"));
}

#[test]
#[cfg(feature = "entry")]
fn the_library_file_builds_with_the_entry() {
    assert!(builds(
        "guatiao-source-remote",
        &["guatiao-source-remote/entry"],
        "entry_link_on"
    ));
}
