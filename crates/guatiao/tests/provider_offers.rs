// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! An offer is only what can be called: no default instance where there
//! is none, no object kind served by a provider, a configuration checked
//! before the provider is asked, and a panic in an instance's `Drop`
//! stopped at the boundary.

#![cfg(all(feature = "provider", feature = "registry"))]

use core::ffi::c_void;
use core::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

use greeter_kind::{Conversation, ConversationVtable, Counter, Greeter};
use guatiao::library::kind::{LibraryParts, ProviderDecl, ProviderParts};
use guatiao::library::{Host, InstantiateError, KindMismatch, KindTable, ProviderError, Registry};
use guatiao::schema::ValidationError;
use guatiao::{Map, Value};

/// Built only from a configuration: no default instance.
#[derive(guatiao::Schema, guatiao::FromValue, guatiao::Provider)]
#[provider(Counter, config)]
pub struct Configured {
    start: i64,
}

impl Counter for Configured {
    fn count(&self) -> i64 {
        self.start
    }
}

/// Its own one instance.
#[derive(Default, guatiao::Provider)]
#[provider(Counter)]
pub struct Plain;

impl Counter for Plain {
    fn count(&self) -> i64 {
        1
    }
}

/// An instance whose `Drop` panics when it was built with `n == 1`.
#[derive(guatiao::Schema, guatiao::FromValue, guatiao::Provider)]
#[provider(Counter, config)]
pub struct Boom {
    n: i64,
}

impl Counter for Boom {
    fn count(&self) -> i64 {
        self.n
    }
}

impl Drop for Boom {
    fn drop(&mut self) {
        if self.n == 1 {
            panic!("a provider bug in Drop");
        }
    }
}

#[guatiao::kind]
pub trait Increment: Send + Sync {
    fn increment(&self);
}

#[derive(guatiao::Schema, guatiao::FromValue)]
struct SharedCounterConfig {
    start: i64,
}

#[derive(guatiao::Provider)]
#[provider(Counter, Increment, config = SharedCounterConfig)]
struct SharedCounter(AtomicI64);

static BUILDS: AtomicUsize = AtomicUsize::new(0);
static DESTROYS: AtomicUsize = AtomicUsize::new(0);

impl TryFrom<SharedCounterConfig> for SharedCounter {
    type Error = ProviderError;

    fn try_from(config: SharedCounterConfig) -> Result<Self, Self::Error> {
        BUILDS.fetch_add(1, Ordering::SeqCst);
        Ok(Self(AtomicI64::new(config.start)))
    }
}

impl Counter for SharedCounter {
    fn count(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

impl Increment for SharedCounter {
    fn increment(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

impl Drop for SharedCounter {
    fn drop(&mut self) {
        DESTROYS.fetch_add(1, Ordering::SeqCst);
    }
}

guatiao::local_providers!(
    id = "offers",
    version = "1.0.0",
    providers = [Configured, Plain, Boom, SharedCounter]
);

fn registry() -> Registry {
    let mut registry = Registry::new("offers-tests", "1.0");
    registry
        .register_local("offers", library)
        .expect("the linked library registers")
        .loaded()
        .expect("it accepts this host");
    registry
}

fn config(key: &str, value: i64) -> Value {
    let mut map = Map::new();
    map.set(key, value);
    map.into()
}

#[test]
fn an_instantiated_provider_answers_sibling_kinds_until_the_last_drop() {
    enum Entry {
        Offer,
        Provider,
        Info,
    }

    let config = config("start", 5);
    for drop_original_first in [true, false] {
        for entry in [Entry::Offer, Entry::Provider, Entry::Info] {
            let builds = BUILDS.load(Ordering::SeqCst);
            let mut registry = registry();
            let key = "guatiao_shared_counter";
            let counter = match entry {
                Entry::Offer => registry
                    .offer::<dyn Counter>(key)
                    .unwrap()
                    .unwrap()
                    .instantiate(&config),
                Entry::Provider => registry
                    .provider(key)
                    .unwrap()
                    .instantiate::<dyn Counter>(&config),
                Entry::Info => SharedCounter::provider(registry.host(), guatiao::Alloc::rust())
                    .unwrap()
                    .info()
                    .instantiate::<dyn Counter>(&config),
            }
            .unwrap();
            drop(registry);

            let increment = counter.sibling::<dyn Increment>().unwrap();
            assert_eq!(counter.ctx(), increment.ctx());
            assert_eq!(counter.count(), 5);
            increment.increment();
            assert_eq!(counter.count(), 6);
            assert_eq!(BUILDS.load(Ordering::SeqCst), builds + 1);
            assert_eq!(DESTROYS.load(Ordering::SeqCst), builds);

            if drop_original_first {
                drop(counter);
                assert_eq!(DESTROYS.load(Ordering::SeqCst), builds);
                increment.increment();
                drop(increment);
            } else {
                drop(increment);
                assert_eq!(DESTROYS.load(Ordering::SeqCst), builds);
                assert_eq!(counter.count(), 6);
                drop(counter);
            }
            assert_eq!(DESTROYS.load(Ordering::SeqCst), builds + 1);
        }
    }

    let builds = BUILDS.load(Ordering::SeqCst);
    let instance = registry()
        .provider("guatiao_shared_counter")
        .unwrap()
        .instantiate::<dyn Counter>(&config)
        .unwrap();
    let remote = instance.remote().clone();
    drop(instance);
    assert_eq!(DESTROYS.load(Ordering::SeqCst), builds);
    assert_eq!(remote.as_dyn().count(), 5);
    drop(remote);
    assert_eq!(DESTROYS.load(Ordering::SeqCst), builds + 1);
}

#[test]
fn an_instantiated_provider_refuses_a_sibling_kind_it_does_not_serve() {
    let instance = registry()
        .offer::<dyn Counter>("guatiao_configured")
        .unwrap()
        .unwrap()
        .instantiate(&config("start", 5))
        .unwrap();
    assert!(matches!(
        instance.sibling::<dyn Greeter>(),
        Err(KindMismatch::NoTable)
    ));
    assert_eq!(instance.count(), 5);
}

#[test]
fn a_provider_built_only_from_a_configuration_offers_no_default_instance() {
    let registry = registry();
    let configured = registry
        .offer::<dyn Counter>("guatiao_configured")
        .expect("filed under its id")
        .expect("a valid table");
    assert!(configured.builds_instances());
    assert!(
        configured.default_instance().is_none(),
        "its ctx is null: nothing to call until it is instantiated"
    );
    assert!(
        configured.remote().is_none(),
        "nor a proxy, whose infallible methods could only panic"
    );
    assert!(matches!(
        registry
            .provider("guatiao_configured")
            .expect("filed under its id")
            .as_kind::<dyn Counter>(),
        Ok(None)
    ));
    let built = configured
        .instantiate(&config("start", 5))
        .expect("a fitting configuration builds");
    assert_eq!(built.count(), 5);
    assert!(configured.boxed().is_none());

    let plain = registry
        .offer::<dyn Counter>("guatiao_plain")
        .expect("filed under its id")
        .expect("a valid table");
    assert_eq!(plain.default_instance().map(|c| c.count()), Some(1));
    assert_eq!(plain.remote().map(|r| r.as_dyn().count()), Some(1));
    let plain_kind = registry
        .provider("guatiao_plain")
        .expect("filed under its id")
        .as_kind::<dyn Counter>()
        .expect("a valid table")
        .expect("its own instance");
    assert_eq!(plain_kind.as_dyn().count(), 1);
    assert_eq!(plain.boxed().map(|c| c.count()), Some(1));
}

#[test]
fn a_configuration_is_checked_against_the_schema_before_the_provider_is_asked() {
    let registry = registry();
    let configured = registry
        .offer::<dyn Counter>("guatiao_configured")
        .unwrap()
        .unwrap();
    match configured.instantiate(&config("strat", 5)) {
        Err(InstantiateError::Invalid(ValidationError::UnknownOption { key, known })) => {
            assert_eq!(key, "strat");
            assert_eq!(known, ["start"], "the known keys, to suggest from");
        }
        other => panic!("a misspelled setting is refused by name: {other:?}"),
    }
    let mut wrong = Map::new();
    wrong.set("start", "five");
    assert!(matches!(
        configured.instantiate(&Value::from(wrong)),
        Err(InstantiateError::Invalid(ValidationError::BadValue { .. }))
    ));
    let e = configured
        .instantiate(&Value::from(Map::new()))
        .unwrap_err();
    assert_eq!(e.status(), guatiao::Status::GUATIAO_ERR_BAD_VALUE, "{e}");
}

#[test]
fn a_panicking_instance_drop_stops_at_the_destroy_slot() {
    let registry = registry();
    let boom = registry
        .offer::<dyn Counter>("guatiao_boom")
        .unwrap()
        .unwrap();
    let instance = boom.instantiate(&config("n", 1)).expect("builds");
    assert_eq!(instance.count(), 1);
    // The derive's `destroy` slot is `extern "C"`: a panic out of it would
    // abort the whole test binary here.
    drop(instance);
    let calm = boom.instantiate(&config("n", 2)).expect("builds");
    assert_eq!(
        calm.count(),
        2,
        "the provider still answers after the panic"
    );
}

/// A conversation, to put behind a provider descriptor written by hand.
struct Talk {
    turns: i64,
}

impl Conversation for Talk {
    fn say(&mut self, _what: &str) -> Result<(), ProviderError> {
        self.turns += 1;
        Ok(())
    }
    fn read(&mut self, _dst: &mut [u8]) -> i64 {
        0
    }
    fn turns(&self) -> i64 {
        self.turns
    }
}

/// A hand-built library whose one provider claims an object kind, with a
/// real table for it: what a C library could declare.
fn object_library(_host: Host) -> Option<LibraryParts> {
    let table: &'static ConversationVtable = Box::leak(Box::new(ConversationVtable::of::<Talk>()));
    let ctx: *mut c_void = Box::into_raw(Box::new(Talk { turns: 41 })).cast();
    // The table is `Conversation`'s, built for `Talk`, and `ctx` is a
    // leaked `Talk`; both live for the process. That the registry still
    // refuses to serve it is the property under test.
    let provider = ProviderParts::builder("talker")
        .name("Talker")
        .kinds(&["conversation"])
        .table(KindTable::new(
            "conversation",
            (table as *const ConversationVtable).cast(),
            size_of::<ConversationVtable>(),
        ))
        .ctx(ctx)
        .build();
    Some(LibraryParts::new("objects", "1.0.0", vec![provider]))
}

#[test]
fn an_object_kind_is_never_served_by_a_provider() {
    let mut registry = Registry::new("offers-tests", "1.0");
    registry
        .register_local("objects", object_library)
        .unwrap()
        .loaded()
        .expect("it registers");
    assert_eq!(registry.offers::<dyn Conversation>().count(), 0);
    let mismatches: Vec<_> = registry
        .mismatches::<dyn Conversation>()
        .map(|(p, why)| (p.id().to_string(), why))
        .collect();
    assert_eq!(
        mismatches,
        [("talker".to_string(), KindMismatch::ObjectKind)]
    );
    assert!(matches!(
        registry
            .provider("talker")
            .unwrap()
            .as_kind::<dyn Conversation>(),
        Err(KindMismatch::ObjectKind)
    ));
}

/// The long form's `unload = <fn>`: asked after the live counts, and
/// bound outside the macro's `unsafe`, so a plain function path is what it
/// takes.
mod unloading {
    use core::sync::atomic::{AtomicUsize, Ordering};

    use greeter_kind::Counter;

    static ASKED: AtomicUsize = AtomicUsize::new(0);

    /// The library's own say, counted.
    unsafe extern "C" fn refuse() -> guatiao::Status {
        ASKED.fetch_add(1, Ordering::SeqCst);
        guatiao::Status::GUATIAO_ERR_BUSY
    }

    #[derive(Default, guatiao::Provider)]
    #[provider(Counter)]
    pub struct Idle;

    impl Counter for Idle {
        fn count(&self) -> i64 {
            0
        }
    }

    guatiao::providers!(
        id = "unloading",
        version = "1.0.0",
        providers = [Idle],
        unload = refuse
    );

    #[test]
    fn the_long_forms_unload_is_asked_after_the_counts() {
        assert_eq!(__guatiao_unload(), guatiao::Status::GUATIAO_ERR_BUSY);
        assert_eq!(
            ASKED.load(Ordering::SeqCst),
            1,
            "nothing alive, so it was asked"
        );
    }
}
