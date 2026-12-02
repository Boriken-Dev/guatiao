// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A library written in Python asks the host that loaded it for providers:
//! from a slot it lists the providers of a kind, finds one by key, binds it
//! as the kind and calls it. The host registers a provider written in Rust.
//!
//! The bridge is this crate's cdylib, which `cargo test` does not build:
//! `cargo build` first, or these state a skip.

extern crate alloc;

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use guatiao::library::{ProviderError, Registry};
use guatiao::{List, Map, Status};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[path = "../../../testing/artifacts.rs"]
mod artifacts;

fn bridge() -> Option<PathBuf> {
    artifacts::library("guatiao_source_py")
}

fn text_list(items: &[PathBuf]) -> List {
    let mut list = List::new();
    for item in items {
        list.push(item.to_string_lossy().as_ref());
    }
    list
}

/// On Windows, the Python installation the bridge's `python3.dll` is
/// mapped from: the first directory on `PATH` holding it beside a `Lib`.
fn python_home() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .find(|dir| dir.join("python3.dll").is_file() && dir.join("Lib").is_dir())
}

/// Echoes text: what the host serves, and the library finds.
#[guatiao::kind]
pub trait Echoer: Send + Sync {
    /// The text, marked.
    fn echo(&self, text: &str) -> String;
}

/// What the library in Python serves: each slot asks its host.
#[guatiao::kind]
pub trait Relay: Send + Sync {
    /// The first available echoer's echo of `text`.
    fn relay(&self, text: &str) -> Result<String, ProviderError>;
    /// How many providers of `kind` the host lists.
    fn count(&self, kind: &str) -> i64;
    /// Whether the host files a provider under `key`.
    fn knows(&self, key: &str) -> bool;
    /// The keys of the providers of `kind`, comma separated.
    fn keys(&self, kind: &str) -> Result<String, ProviderError>;
    /// The provider filed under `key`, refused when none is.
    fn must_get(&self, key: &str) -> Result<String, ProviderError>;
    /// How many echoers the host listed while the module loaded.
    fn seen_at_load(&self) -> i64;
}

#[derive(Default, guatiao::Provider)]
#[provider(kinds(Echoer), id = "rust_echo_loud")]
pub struct Loud;

impl Echoer for Loud {
    fn echo(&self, text: &str) -> String {
        format!("echo: {text}")
    }
}

guatiao::local_providers!(id = "rust_echo", version = "1.0.0", providers = [Loud]);

/// The interpreter is the process's, and a module imported by two hosts at
/// once is one module: the cases take turns.
static TURN: Mutex<()> = Mutex::new(());

fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A registry whose source serves `tests/python/host_probe.py`.
fn host_with_source(name: &str) -> Option<Registry> {
    let bridge = bridge()?;
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let python = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/python");
    let manifest = dir.join("host_probe.guatiao");
    std::fs::write(
        &manifest,
        format!(
            "type = \"python\"\nmodule = \"host_probe\"\nversion = \"0.1.0\"\nkinds = [\"relay\"]\npaths = [{:?}]\n",
            python.display().to_string()
        ),
    )
    .unwrap();
    let mut config = Map::new();
    config.set("manifests", text_list(&[manifest]));
    config.set(
        "paths",
        text_list(&[repo().join("bindings/python/guatiao/src")]),
    );
    if cfg!(windows) {
        let home =
            python_home().expect("a Python installation on PATH, as the bridge built against");
        config.set("import_dirs", text_list(&[home]));
    }
    let mut registry = Registry::new(name, "1.0");
    registry
        .add_source_file(&bridge, &config)
        .unwrap_or_else(|e| panic!("the bridge was refused: {e}"));
    Some(registry)
}

fn register_echo(registry: &mut Registry) {
    registry
        .register_local("rust_echo", library)
        .expect("it registers")
        .loaded()
        .expect("it accepts this host");
}

#[test]
fn a_slot_finds_binds_and_calls_a_provider_of_the_host() {
    let _turn = turn();
    let Some(mut registry) = host_with_source("host_services_found") else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    register_echo(&mut registry);
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let relay = registry
        .offer::<dyn Relay>("host_probe_asker")
        .expect("served")
        .expect("as the trait")
        .shared()
        .expect("an instance");
    assert_eq!(relay.relay("hi").expect("echoed"), "echo: hi");
    assert_eq!(relay.count("echoer"), 1);
    assert_eq!(relay.keys("echoer").expect("keys"), "rust_echo_loud");
    assert!(relay.knows("rust_echo_loud"));
    assert_eq!(relay.must_get("rust_echo_loud").unwrap(), "rust_echo_loud");
}

#[test]
fn a_kind_nobody_serves_lists_nothing_and_an_unknown_key_is_not_found() {
    let _turn = turn();
    let Some(mut registry) = host_with_source("host_services_empty") else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    register_echo(&mut registry);
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let relay = registry
        .offer::<dyn Relay>("host_probe_asker")
        .expect("served")
        .expect("as the trait")
        .shared()
        .expect("an instance");
    assert_eq!(relay.count("nobody-serves-this"), 0);
    assert_eq!(relay.keys("nobody-serves-this").unwrap(), "");
    assert!(!relay.knows("nothing_filed_here"));
    let refused = relay.must_get("nothing_filed_here").expect_err("not found");
    assert_eq!(refused.status, Status::GUATIAO_ERR_NOT_FOUND, "{refused:?}");
}

#[test]
fn a_lookup_while_the_module_loads_sees_only_the_libraries_registered_before_it() {
    let _turn = turn();
    let Some(mut registry) = host_with_source("host_services_describe") else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    // The library loads first: the echoer is not there yet.
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    register_echo(&mut registry);
    let relay = registry
        .offer::<dyn Relay>("host_probe_asker")
        .expect("served")
        .expect("as the trait")
        .shared()
        .expect("an instance");
    assert_eq!(
        relay.seen_at_load(),
        0,
        "nothing was registered when it loaded"
    );
    assert_eq!(relay.count("echoer"), 1, "a slot sees it now");
    assert_eq!(relay.relay("late").unwrap(), "echo: late");
}

/// The relay a source scoped to `kinds` serves, with the echoer registered.
fn scoped_relay(
    name: &str,
    kinds: &[&str],
) -> Option<(Registry, impl core::ops::Deref<Target = dyn Relay>)> {
    let mut registry = host_with_source(name)?;
    register_echo(&mut registry);
    let source = registry.sources().remove(0);
    registry.scope_source(&source, kinds).expect("scoped");
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let relay = registry
        .offer::<dyn Relay>("host_probe_asker")
        .expect("served")
        .expect("as the trait")
        .shared()
        .expect("an instance");
    Some((registry, relay))
}

#[test]
fn a_source_scoped_to_other_kinds_hides_the_echoer_as_an_absent_one() {
    let _turn = turn();
    let Some((_registry, relay)) = scoped_relay("host_services_scoped_out", &["relay"]) else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    assert_eq!(relay.count("echoer"), 0, "the kind is out of scope");
    assert_eq!(relay.keys("echoer").unwrap(), "");
    assert!(!relay.knows("rust_echo_loud"), "the key is out of scope");
    let hidden = relay.must_get("rust_echo_loud").expect_err("hidden");
    let unknown = relay.must_get("rust_echo_louc").expect_err("unknown");
    assert_eq!(hidden.status, Status::GUATIAO_ERR_NOT_FOUND, "{hidden:?}");
    assert_eq!(hidden.status, unknown.status);
    // The words differ only in the key asked for.
    assert_eq!(
        hidden.message.replace("rust_echo_loud", "KEY"),
        unknown.message.replace("rust_echo_louc", "KEY")
    );
    let refused = relay.relay("hi").expect_err("nothing to bind");
    assert_eq!(refused.status, Status::GUATIAO_ERR_NOT_FOUND, "{refused:?}");
    assert_eq!(relay.count("relay"), 1, "its own kind is in scope");
}

#[test]
fn a_source_scoped_to_the_echoer_finds_and_binds_it() {
    let _turn = turn();
    let Some((_registry, relay)) = scoped_relay("host_services_scoped_in", &["echoer"]) else {
        println!("skipped: the bridge is not built beside this test; `cargo build` first");
        return;
    };
    assert_eq!(relay.relay("hi").expect("echoed"), "echo: hi");
    assert_eq!(relay.count("echoer"), 1);
    assert!(relay.knows("rust_echo_loud"));
    assert_eq!(relay.count("relay"), 0, "the library's own kind is not");
}
