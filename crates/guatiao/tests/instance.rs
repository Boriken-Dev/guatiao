// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A provider built from an `Arc` the program already holds: the same
//! instance a handle calls, dropped once, and the same descriptor a
//! derived provider of the same type gives.

#![cfg(all(feature = "provider", feature = "registry"))]
extern crate alloc;

use alloc::sync::Arc;
use core::sync::atomic::{AtomicUsize, Ordering};

use greeter_kind::{Counter, Greeter};
use guatiao::Map;
use guatiao::library::kind::{LibraryParts, ProviderDecl, ProviderParts};
use guatiao::library::{ProviderError, Registry};
use guatiao::value::convert::TryAsRef;

/// One value, two kinds. `calls` counts every slot, of either kind.
#[derive(Default, guatiao::Provider)]
#[provider(Counter, Greeter)]
struct Both {
    calls: AtomicUsize,
}

impl Counter for Both {
    fn count(&self) -> i64 {
        self.calls.fetch_add(1, Ordering::SeqCst) as i64 + 1
    }
}

impl Greeter for Both {
    fn greet(&self, name: &str) -> Result<Map, ProviderError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut answer = Map::new();
        answer.set("greeting", name);
        Ok(answer)
    }
}

/// Dropped into `drops`, so a test can see the one `Arc` go.
struct Counted {
    calls: AtomicUsize,
    drops: Arc<AtomicUsize>,
}

impl Counter for Counted {
    fn count(&self) -> i64 {
        self.calls.fetch_add(1, Ordering::SeqCst) as i64 + 1
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
    }
}

fn register(provider: ProviderParts) -> Registry {
    let mut registry = Registry::new("instance-tests", "1.0");
    registry
        .register_local("lib", move |_| {
            Some(LibraryParts::new("lib", "1.0.0", vec![provider]))
        })
        .expect("registers")
        .loaded()
        .expect("loaded");
    registry
}

/// Kind names, each table's bytes, and the kind description document.
#[derive(Debug, PartialEq, Eq)]
struct Descriptor {
    kinds: Vec<String>,
    tables: Vec<(String, Vec<u8>)>,
    document: Option<String>,
}

/// What `parts` publishes: kind names, table bytes, kind descriptions.
fn descriptor(parts: &ProviderParts) -> Descriptor {
    let view = parts.info().view().expect("the descriptor reads");
    let tables = view
        .tables()
        .iter()
        .map(|(kind, table, size)| {
            // SAFETY: the view's lease owns `size` readable bytes at `table`.
            let bytes = unsafe { core::slice::from_raw_parts(table.cast::<u8>(), *size) };
            (kind.clone(), bytes.to_vec())
        })
        .collect();
    Descriptor {
        kinds: view.kinds().to_vec(),
        tables,
        document: view.kind_descriptions().map(str::to_owned),
    }
}

/// The program's own `Arc` sees a call made through a registry handle.
#[test]
fn a_handle_calls_the_instance_the_program_holds() {
    let core = Arc::new(Both::default());
    let provider = ProviderParts::builder("core")
        .instance(Arc::clone(&core), |i| i.serves::<dyn Counter>())
        .build();
    let registry = register(provider);
    let handle = registry
        .offer::<dyn Counter>("core")
        .expect("filed under its id")
        .expect("a valid table")
        .shared()
        .expect("its default instance");
    assert_eq!(handle.count(), 1);
    assert_eq!(core.calls.load(Ordering::SeqCst), 1);
}

/// One instance serves two kinds, and a call of either reaches it.
#[test]
fn one_instance_serves_two_kinds() {
    let core = Arc::new(Both::default());
    let provider = ProviderParts::builder("both")
        .instance(Arc::clone(&core), |i| {
            i.serves::<dyn Counter>().serves::<dyn Greeter>()
        })
        .build();
    let registry = register(provider);
    let counter = registry
        .offer::<dyn Counter>("both")
        .expect("filed under its id")
        .expect("a valid table")
        .shared()
        .expect("its default instance");
    let greeter = registry
        .offer::<dyn Greeter>("both")
        .expect("filed under its id")
        .expect("a valid table")
        .shared()
        .expect("its default instance");
    assert_eq!(counter.count(), 1);
    let greeting = greeter.greet("ada").expect("greets");
    assert_eq!(
        greeting
            .get("greeting")
            .and_then(TryAsRef::<str>::try_as_ref),
        Some("ada")
    );
    assert_eq!(core.calls.load(Ordering::SeqCst), 2);
}

/// The instance is dropped once: after the registry, its handles and the
/// program's own `Arc` are gone, and not while a handle still lives.
#[test]
fn the_instance_is_dropped_once_after_the_handle() {
    let drops = Arc::new(AtomicUsize::new(0));
    let mine = Arc::new(Counted {
        calls: AtomicUsize::new(0),
        drops: Arc::clone(&drops),
    });
    let provider = ProviderParts::builder("counted")
        .instance(Arc::clone(&mine), |i| i.serves::<dyn Counter>())
        .build();
    let registry = register(provider);
    let handle = registry
        .offer::<dyn Counter>("counted")
        .expect("filed under its id")
        .expect("a valid table")
        .shared()
        .expect("its default instance");
    assert_eq!(handle.count(), 1);
    assert_eq!(drops.load(Ordering::SeqCst), 0);

    drop(mine);
    drop(registry);
    assert_eq!(drops.load(Ordering::SeqCst), 0, "a handle keeps the parts");
    assert_eq!(handle.count(), 2);

    drop(handle);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
}

/// The descriptor matches what `#[derive(Provider)]` builds for the same
/// type and kinds. A later `kind_descriptions` replaces the document.
#[test]
fn the_descriptor_matches_a_derived_provider() {
    let mut host = Registry::new("instance-tests", "1.0");
    let derived = Both::provider(host.host(), guatiao::Alloc::rust()).expect("derives");
    let built = ProviderParts::builder("both")
        .instance(Arc::new(Both::default()), |i| {
            i.serves::<dyn Counter>().serves::<dyn Greeter>()
        })
        .build();
    assert_eq!(descriptor(&built), descriptor(&derived));

    let replaced = ProviderParts::builder("both")
        .instance(Arc::new(Both::default()), |i| {
            i.serves::<dyn Counter>().serves::<dyn Greeter>()
        })
        .kind_descriptions(String::from("other"))
        .build();
    assert_eq!(
        replaced.info().view().expect("reads").kind_descriptions(),
        Some("other")
    );
}

/// A second `instance` takes the first one's place: its kinds and tables
/// go, and what was given by hand stays.
#[test]
fn a_later_instance_replaces_the_first() {
    let first = Arc::new(Both::default());
    let second = Arc::new(Both::default());
    let provider = ProviderParts::builder("core")
        .kinds(&["by_hand"])
        .instance(Arc::clone(&first), |i| {
            i.serves::<dyn Counter>().serves::<dyn Greeter>()
        })
        .kinds(&["after"])
        .instance(Arc::clone(&second), |i| i.serves::<dyn Counter>())
        .build();
    let published = descriptor(&provider);
    assert_eq!(published.kinds, ["by_hand", "after", "counter"]);
    assert_eq!(published.tables.len(), 1);
    let document = published.document.expect("describes its kind");
    assert!(document.contains("\"counter\"") && !document.contains("\"greeter\""));

    let registry = register(provider);
    let handle = registry
        .offer::<dyn Counter>("core")
        .expect("filed under its id")
        .expect("a valid table")
        .shared()
        .expect("its default instance");
    assert_eq!(handle.count(), 1);
    assert_eq!(second.calls.load(Ordering::SeqCst), 1);
    assert_eq!(first.calls.load(Ordering::SeqCst), 0);
}
