// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A process has one foreign loader: a later start with the same settings
//! answers it, and one with other settings is refused rather than handed a
//! loader that ignores them. A registry told no settings shares it; one told
//! other settings refuses to load through it.
//!
//! A test target of its own, so that its start is the first in the process.
//! `GUATIAO_LIBRARY_DIR` names a directory of guatiao libraries built for the
//! system C library (`cargo build -p derived_greeter`); without it the
//! registry half says it skipped, and fails under `GUATIAO_REQUIRE_ALL=1`.

#![cfg(guatiao_foreign)]

use std::path::PathBuf;

use guatiao::library::foreign::{Error, Foreign, Settings};
use guatiao::library::{Dlopen, Registry};

fn settings() -> Settings {
    let mut s = Settings::default();
    // A glibc host's own C library already handles signal 33.
    s.allow_reserved_signal_handlers = cfg!(target_env = "gnu");
    s
}

fn library_dir() -> Option<PathBuf> {
    match std::env::var_os("GUATIAO_LIBRARY_DIR") {
        Some(dir) => Some(PathBuf::from(dir)),
        None if std::env::var_os("GUATIAO_REQUIRE_ALL").is_some() => {
            panic!("GUATIAO_LIBRARY_DIR names no directory of libraries built for glibc")
        }
        None => {
            eprintln!(
                "skipped: GUATIAO_LIBRARY_DIR names no directory of libraries built for glibc"
            );
            None
        }
    }
}

#[test]
fn a_second_start_with_other_settings_is_refused_and_the_same_ones_share() {
    let mut first = settings();
    first.workers = 2;
    let foreign = Foreign::start(&first).expect("the loader starts");

    let again = Foreign::start(&first).expect("the same settings answer the running loader");
    assert_eq!(again.ld_so(), foreign.ld_so());

    let mut more = first.clone();
    more.workers = 3;
    let refused = Foreign::start(&more).expect_err("other settings are not applied");
    assert!(
        matches!(refused, Error::AlreadyStarted { setting: "workers" }),
        "{refused:?}"
    );
    assert!(refused.to_string().contains("`workers`"), "{refused}");

    // `ld_so` compares by the interpreter it names: the usual one named by
    // its path is the same setting as `None`, and another path is not.
    let mut named = first.clone();
    named.ld_so = Some(foreign.ld_so().to_path_buf());
    assert!(
        Foreign::start(&named).is_ok(),
        "the interpreter named by path"
    );
    let mut other = first.clone();
    other.ld_so = Some(foreign.ld_so().with_file_name("ld-elsewhere.so"));
    assert!(matches!(
        Foreign::start(&other),
        Err(Error::AlreadyStarted { setting: "ld_so" })
    ));
    assert!(Foreign::get().is_some(), "the running loader is unchanged");

    let Some(dir) = library_dir() else { return };
    let path = dir.join("libderived_greeter.so");
    let registry = |told: Option<Settings>| {
        let mut registry = Registry::new("settings-differ", env!("CARGO_PKG_VERSION"));
        if Dlopen::Auto.resolved() != Dlopen::Foreign {
            registry.set_dlopen(Dlopen::Foreign);
        }
        if let Some(settings) = told {
            registry.set_foreign_settings(settings);
        }
        registry
    };
    // Told nothing: the running loader, whatever its settings.
    let mut sharing = registry(None);
    sharing
        .load_file(&path)
        .expect("loads through the running loader")
        .loaded()
        .expect("is a library for this host");
    // Told other settings: refused, naming the one that differs.
    let mut other = registry(Some(more));
    let refused = other
        .load_file(&path)
        .expect_err("a loader running with other settings is not used");
    assert!(refused.to_string().contains("`workers`"), "{refused}");
}
