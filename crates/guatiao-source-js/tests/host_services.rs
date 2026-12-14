// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A library written in JavaScript asks the host that loaded it for
//! providers: from a slot it lists the providers of a kind, finds one by
//! key, binds it as the kind and calls it. The host registers a provider
//! written in Rust.

extern crate alloc;

use alloc::sync::Arc;
use std::path::PathBuf;

use guatiao::library::kind::kind_document;
use guatiao::library::{Candidate, Host, Kind, LocalLibrary, ProviderError, Registry, Source};
use guatiao::{List, Map, Status};
use guatiao_bridge::BridgeSource;
use guatiao_libffi::Libffi;
use guatiao_source_js::JsEngine;

/// Echoes text: what the host serves, and the library finds.
#[guatiao::kind]
pub trait Echoer: Send + Sync {
    /// The text, marked.
    fn echo(&self, text: &str) -> String;
}

/// What the library in JavaScript serves: each slot asks its host.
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
    /// What a provider says of itself, and of a kind it does not serve.
    fn describe(&self, key: &str) -> Result<String, ProviderError>;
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

const ASKER: &str = r#"
import { NotFound, WrongKind } from 'guatiao';
import { Provider } from 'guatiao/provide';
import { kindsOf } from 'guatiao/kinds';
import { providers, get, bind } from 'guatiao/host';

const { relay, echoer } = kindsOf(KINDS);

// What the host listed while this module loaded.
const SEEN_AT_LOAD = providers('echoer').length;

export class Asks extends Provider {
  static kinds = [relay];

  relay(text) {
    for (const view of providers(echoer)) {
      if (view.available()) return bind(view, echoer).echo(text);
    }
    throw new NotFound('no echoer is available');
  }

  count(kind) {
    return providers(kind).length;
  }

  knows(key) {
    try {
      get(key);
    } catch (e) {
      if (e instanceof NotFound) return false;
      throw e;
    }
    return true;
  }

  keys(kind) {
    return providers(kind).map((view) => view.key).join(',');
  }

  mustGet(key) {
    return get(key).key;
  }

  seenAtLoad() {
    return SEEN_AT_LOAD;
  }

  describe(key) {
    const view = get(key);
    let refused = 'accepted';
    try {
      bind(view, relay);
    } catch (e) {
      refused = e instanceof WrongKind || e instanceof NotFound ? e.name : `other ${e.name}`;
    }
    return `${view.kinds.join('+')} ${view.available()} ${view.whyNot() ?? 'ok'} ${refused}`;
  }
}
"#;

struct Held(Arc<BridgeSource<JsEngine>>);

impl Source for Held {
    fn list(&self, host: Host) -> Result<Vec<Candidate>, ProviderError> {
        self.0.list(host)
    }
    fn open(&self, host: Host, id: &str) -> Result<LocalLibrary<'static>, ProviderError> {
        self.0.open(host, id)
    }
    fn close(&self, id: &str, stamp: &str) {
        self.0.close(id, stamp);
    }
}

/// A scratch directory, removed when it drops so a failing test leaves nothing.
struct Scratch(PathBuf);

impl core::ops::Deref for Scratch {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl AsRef<std::path::Path> for Scratch {
    fn as_ref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("guatiao-js-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    Scratch(dir)
}

/// A registry whose source serves the library above, not yet refreshed.
fn host_with_source(name: &str) -> (Registry, Scratch) {
    let dir = scratch(name);
    let kinds = kind_document(&[
        <dyn Echoer as Kind>::describe,
        <dyn Relay as Kind>::describe,
    ]);
    std::fs::write(dir.join("kinds.json"), &kinds).expect("written");
    std::fs::write(dir.join("asker.js"), ASKER.replace("KINDS", &kinds)).expect("written");
    std::fs::write(
        dir.join("asker.guatiao"),
        "type = \"js\"\nname = \"asker\"\nversion = \"1.0.0\"\nmain = \"asker.js\"\nkinds = [\"relay\"]\n",
    )
    .expect("written");
    let mut config = Map::new();
    let mut dirs = List::new();
    dirs.push(dir.display().to_string().as_str());
    config.set("dirs", dirs);
    let mut files = List::new();
    files.push(dir.join("kinds.json").display().to_string().as_str());
    config.set("kinds", files);
    let mut registry = Registry::new(name, "1.0");
    let source = Arc::new(
        BridgeSource::<JsEngine>::pinned(
            registry.host(),
            guatiao_bridge::BridgeSettings::from_map(&config)
                .expect("settings the source declares"),
            "js-host-services",
        )
        .expect("QuickJS starts")
        .with_mechanism(Arc::new(Libffi)),
    );
    registry.add_source("js", Held(source)).expect("added");
    (registry, dir)
}

fn register_echo(registry: &mut Registry) {
    registry
        .register_local("rust_echo", library)
        .expect("it registers")
        .loaded()
        .expect("it accepts this host");
}

fn asker(registry: &Registry) -> impl core::ops::Deref<Target = dyn Relay> {
    registry
        .offer::<dyn Relay>("asker_asks")
        .expect("served")
        .expect("as the trait")
        .shared()
        .expect("an instance")
}

#[test]
fn a_slot_finds_binds_and_calls_a_provider_of_the_host() {
    let (mut registry, dir) = host_with_source("host-services-found");
    register_echo(&mut registry);
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let relay = asker(&registry);
    assert_eq!(relay.relay("hi").expect("echoed"), "echo: hi");
    assert_eq!(relay.count("echoer"), 1);
    assert_eq!(relay.keys("echoer").expect("keys"), "rust_echo_loud");
    assert!(relay.knows("rust_echo_loud"));
    assert_eq!(relay.must_get("rust_echo_loud").unwrap(), "rust_echo_loud");
    assert_eq!(
        relay.describe("rust_echo_loud").unwrap(),
        "echoer true ok NotFound"
    );
    drop(relay);
    drop(registry);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_kind_nobody_serves_lists_nothing_and_an_unknown_key_is_not_found() {
    let (mut registry, dir) = host_with_source("host-services-empty");
    register_echo(&mut registry);
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let relay = asker(&registry);
    assert_eq!(relay.count("nobody-serves-this"), 0);
    assert_eq!(relay.keys("nobody-serves-this").unwrap(), "");
    assert!(!relay.knows("nothing_filed_here"));
    let refused = relay.must_get("nothing_filed_here").expect_err("not found");
    assert_eq!(refused.status, Status::GUATIAO_ERR_NOT_FOUND, "{refused:?}");
    drop(relay);
    drop(registry);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_lookup_while_the_module_loads_sees_only_the_libraries_registered_before_it() {
    let (mut registry, dir) = host_with_source("host-services-describe");
    // The library loads first: the echoer is not there yet.
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    register_echo(&mut registry);
    let relay = asker(&registry);
    assert_eq!(
        relay.seen_at_load(),
        0,
        "nothing was registered when it loaded"
    );
    assert_eq!(relay.count("echoer"), 1, "a slot sees it now");
    assert_eq!(relay.relay("late").unwrap(), "echo: late");
    drop(relay);
    drop(registry);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_source_scoped_to_other_kinds_hides_the_echoer_as_an_absent_one() {
    let (mut registry, dir) = host_with_source("host-services-scoped-out");
    register_echo(&mut registry);
    registry.scope_source("js", &["relay"]).expect("scoped");
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let relay = asker(&registry);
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
    drop(relay);
    drop(registry);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_source_scoped_to_the_echoer_finds_and_binds_it() {
    let (mut registry, dir) = host_with_source("host-services-scoped-in");
    register_echo(&mut registry);
    registry.scope_source("js", &["echoer"]).expect("scoped");
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let relay = asker(&registry);
    assert_eq!(relay.relay("hi").expect("echoed"), "echo: hi");
    assert_eq!(relay.count("echoer"), 1);
    assert!(relay.knows("rust_echo_loud"));
    assert_eq!(relay.count("relay"), 0, "the library's own kind is not");
    drop(relay);
    drop(registry);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unscoped_source_sees_everything_as_before() {
    let (mut registry, dir) = host_with_source("host-services-unscoped");
    register_echo(&mut registry);
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let relay = asker(&registry);
    assert_eq!(relay.count("echoer"), 1);
    assert_eq!(relay.count("relay"), 1);
    drop(relay);
    drop(registry);
    assert!(
        Registry::new("none", "1.0")
            .scope_source("js", &[])
            .is_err()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Opens `narrow` libraries with the narrow host and every other with the
/// one it was given: one engine, two reaches.
struct Mixed {
    source: Arc<BridgeSource<JsEngine>>,
    narrow: Host,
}

impl Source for Mixed {
    fn list(&self, host: Host) -> Result<Vec<Candidate>, ProviderError> {
        self.source.list(host)
    }
    fn open(&self, host: Host, id: &str) -> Result<LocalLibrary<'static>, ProviderError> {
        let host = if id.starts_with("narrow") {
            self.narrow
        } else {
            host
        };
        self.source.open(host, id)
    }
    fn close(&self, id: &str, stamp: &str) {
        self.source.close(id, stamp);
    }
}

#[test]
fn a_library_keeps_the_host_it_opened_with_whatever_opens_after_it() {
    let dir = scratch("host-services-mixed");
    let kinds = kind_document(&[
        <dyn Echoer as Kind>::describe,
        <dyn Relay as Kind>::describe,
    ]);
    std::fs::write(dir.join("kinds.json"), &kinds).expect("written");
    // Opened in this order: narrow_a, wide_m, narrow_z.
    for id in ["narrow_a", "wide_m", "narrow_z"] {
        std::fs::write(
            dir.join(format!("{id}.js")),
            ASKER.replace("KINDS", &kinds).replace("Asks", "Probe"),
        )
        .expect("written");
        std::fs::write(
            dir.join(format!("{id}.guatiao")),
            format!(
                "type = \"js\"\nname = \"{id}\"\nversion = \"1.0.0\"\nmain = \"{id}.js\"\nkinds = [\"relay\"]\n"
            ),
        )
        .expect("written");
    }
    let mut config = Map::new();
    let mut dirs = List::new();
    dirs.push(dir.display().to_string().as_str());
    config.set("dirs", dirs);
    let mut files = List::new();
    files.push(dir.join("kinds.json").display().to_string().as_str());
    config.set("kinds", files);
    let mut registry = Registry::new("mixed", "1.0");
    let source = Arc::new(
        BridgeSource::<JsEngine>::pinned(
            registry.host(),
            guatiao_bridge::BridgeSettings::from_map(&config)
                .expect("settings the source declares"),
            "js-host-services-mixed",
        )
        .expect("QuickJS starts")
        .with_mechanism(Arc::new(Libffi)),
    );
    let narrow = registry.host_scoped(&["relay"]);
    registry
        .add_source("js", Mixed { source, narrow })
        .expect("added");
    register_echo(&mut registry);
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    for (id, sees) in [("narrow_a", 0), ("wide_m", 1), ("narrow_z", 0)] {
        let relay = registry
            .offer::<dyn Relay>(&format!("{id}_probe"))
            .expect("served")
            .expect("as the trait")
            .shared()
            .expect("an instance");
        assert_eq!(relay.count("echoer"), sees, "{id}");
        assert_eq!(relay.knows("rust_echo_loud"), sees == 1, "{id}");
    }
    drop(registry);
    let _ = std::fs::remove_dir_all(&dir);
}
