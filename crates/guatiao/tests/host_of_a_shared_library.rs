// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A file is mapped once per process, and every registry that loads it
//! enters it once with its own host. Which registry a library's own
//! lookups reach is then up to the library: the example library keeps the
//! host of its latest entry call, so the registry that loaded it last
//! answers, and its lookups end when that registry is dropped.

#![cfg(all(feature = "load", not(target_env = "musl")))]

use std::path::PathBuf;

use guatiao::library::Registry;
use guatiao::value::status::Status;
use guatiao::value::types::{Str, Value};
use hello_library::EchoVtable;

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

/// One scenario at a time: the example library's kept host is process-wide.
fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static LOADS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOADS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn library_path() -> PathBuf {
    artifacts::library("hello_library").expect("cargo built hello_library")
}

fn loaded(name: &str) -> Registry {
    let mut registry = Registry::new(name, "1.0");
    registry
        .load_file(&library_path())
        .expect("the library loads")
        .loaded()
        .expect("it accepts this host");
    registry
}

/// Calls the library's echo provider in `registry`, which looks the greeter
/// up through the host the library kept.
fn echo(registry: &Registry) -> Status {
    let echo = registry
        .provider("hello_library_echo")
        .expect("the echo registered");
    let (ptr, size) = echo.vtable();
    assert!(size >= size_of::<EchoVtable>());
    // SAFETY: `echo` claims the `echo` kind, whose table the example
    // declares, and the size check above established the slot is present.
    let table = unsafe { &*(ptr as *const EchoVtable) };
    let call = table.echo.expect("an echo declares its slot");
    let mut out = Value::absent();
    // SAFETY: the slot's contract: a readable name and a writable node.
    unsafe { call(echo.ctx(), Str::new("ana"), &mut out) }
}

#[test]
fn the_library_reaches_the_registry_that_loaded_it_last() {
    let _one_at_a_time = one_at_a_time();
    let first = loaded("first");
    let second = loaded("second");
    assert_eq!(echo(&first), Status::GUATIAO_OK);
    assert_eq!(echo(&second), Status::GUATIAO_OK);

    // The first goes: the library's lookups are the second's, which answers.
    drop(first);
    assert_eq!(echo(&second), Status::GUATIAO_OK);
}

#[test]
fn the_library_loses_its_lookups_with_the_registry_it_kept() {
    let _one_at_a_time = one_at_a_time();
    let first = loaded("first");
    let second = loaded("second");
    // The second was entered last: dropping it ends the library's lookups
    // although the first is alive.
    drop(second);
    assert_eq!(echo(&first), Status::GUATIAO_ERR_GONE);
}
