// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A provider built from a configuration is served over a link: the host's
//! offer of it builds instances (INSTANTIATE), each answering with its own
//! settings; a configuration that does not fit is refused in the schema's
//! words by the host and, sent past the host's check, by the server; and
//! letting an instance go reaches the provider's destroy, once.

extern crate alloc;

mod common;

use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use common::{Memory, described, eventually};
use greeter_kind::{Counter, Greeter};
use guatiao::library::kind::InstantiateError;
use guatiao::library::{ProviderError, Registry};
use guatiao::value::convert::TryAsRef;
use guatiao::{Map, Status, Value};
use guatiao_source_remote::{LinkOptions, RemoteSource, Server, Trust};

/// Instances of [`Parrot`] let go on the server, in every test of this binary.
static DROPPED: AtomicUsize = AtomicUsize::new(0);

/// One test at a time, so each reads its own instances' destroys.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// A provider with no default instance: each instance greets with the
/// word it was configured with, and counts what it is asked.
#[derive(guatiao::Schema, guatiao::FromValue, guatiao::Provider)]
#[provider(Greeter, Counter, config)]
pub struct Parrot {
    /// What every greeting starts with.
    word: String,
    #[map(skip)]
    asked: core::sync::atomic::AtomicI64,
}

impl Drop for Parrot {
    fn drop(&mut self) {
        DROPPED.fetch_add(1, Ordering::SeqCst);
    }
}

impl Greeter for Parrot {
    fn greet(&self, name: &str) -> Result<Map, ProviderError> {
        let mut map = Map::new();
        map.set("greeting", format!("{}, {name}", self.word).as_str());
        Ok(map)
    }
}

impl Counter for Parrot {
    fn count(&self) -> i64 {
        self.asked.fetch_add(1, Ordering::Relaxed) + 1
    }
}

guatiao::local_providers!(id = "parrots", version = "1.0.0", providers = [Parrot]);

fn config(word: &str) -> Value {
    let mut map = Map::new();
    map.set("word", word);
    Value::from(map)
}

/// A server of [`Parrot`], a host over memory to it, and the host's
/// registry.
fn pair() -> (Server, RemoteSource, Registry) {
    let mut registry = Registry::new("server", "1.0");
    registry
        .register_local("parrots", library)
        .expect("registers")
        .loaded()
        .expect("loaded");
    let server = Server::new(registry, described(), LinkOptions::new(Trust::Local));
    let source = RemoteSource::new(
        Box::new(Memory(server.clone())),
        LinkOptions::new(Trust::Local),
    );
    let host = common::host(&source);
    (server, source, host)
}

fn greeting(answer: &Map) -> &str {
    answer
        .get("greeting")
        .and_then(TryAsRef::<str>::try_as_ref)
        .expect("a greeting")
}

#[test]
fn a_provider_built_from_a_configuration_is_built_over_the_link_instance_by_instance() {
    let _g = alone();
    let (_server, _source, host) = pair();
    let offer = host
        .offers::<dyn Greeter>()
        .next()
        .expect("the remote provider is offered");
    assert!(offer.builds_instances(), "the catalog says it builds some");
    assert!(
        offer.default_instance().is_none(),
        "and keeps no default instance of its own"
    );
    assert!(offer.config_schema().is_some(), "the schema crossed too");

    let hola = offer.instantiate(&config("hola")).expect("built");
    let ola = offer.instantiate(&config("ola")).expect("built");
    assert_eq!(greeting(&hola.greet("ana").expect("greeted")), "hola, ana");
    assert_eq!(greeting(&ola.greet("ana").expect("greeted")), "ola, ana");

    // One instance serves every kind of the provider: its own counter.
    let counter = host
        .offers::<dyn Counter>()
        .next()
        .expect("the remote provider is offered");
    let counting = counter.instantiate(&config("hallo")).expect("built");
    assert_eq!((counting.count(), counting.count()), (1, 2));
    let other = counter.instantiate(&config("hej")).expect("built");
    assert_eq!(other.count(), 1, "an instance of its own, not the first's");

    // Letting an instance go reaches the provider's destroy, once each.
    let alive = |before: usize| DROPPED.load(Ordering::SeqCst) - before;
    let base = DROPPED.load(Ordering::SeqCst);
    drop(hola);
    eventually("the first instance is destroyed", || alive(base) == 1);
    drop(ola);
    drop(counting);
    drop(other);
    eventually("every instance is destroyed", || alive(base) == 4);
    std::thread::sleep(core::time::Duration::from_millis(50));
    assert_eq!(alive(base), 4, "each destroyed once");
}

#[test]
fn a_configuration_that_does_not_fit_is_refused_in_the_schemas_words() {
    let _g = alone();
    let (_server, source, host) = pair();
    let offer = host
        .offers::<dyn Greeter>()
        .next()
        .expect("the remote provider is offered");
    let mut wrong = Map::new();
    wrong.set("word", 5i64);
    let Err(InstantiateError::Invalid(why)) = offer.instantiate(&Value::from(wrong.clone())) else {
        panic!("the host's own check names the field");
    };
    assert!(why.to_string().contains("word"), "{why}");

    // Past the host's check, the server's own: the same refusal, by words.
    let link = source.link().expect("connected");
    let catalog = link.list().expect("listed");
    let catalog =
        guatiao_source_remote::protocol::catalog::Catalog::from_value(&catalog).expect("a catalog");
    let table = catalog.libraries[0].providers[0].tables[0].table;
    link.open(&catalog.libraries[0].id, &catalog.libraries[0].stamp)
        .expect("opened");
    let refused = link
        .instantiate(table, &Value::from(wrong))
        .expect_err("the server checks too");
    assert_eq!(refused.status, Status::GUATIAO_ERR_BAD_VALUE, "{refused:?}");
    assert!(refused.message().contains("word"), "{refused:?}");
    // A table the link never opened is not a provider to build from.
    let unknown = link
        .instantiate(table + 1000, &config("hola"))
        .expect_err("no such table");
    assert_eq!(unknown.status, Status::GUATIAO_ERR_NOT_FOUND, "{unknown:?}");
    // And one that fits builds, and is let go on request.
    let made = link.instantiate(table, &config("hola")).expect("built");
    assert!(!made.is_empty());
    let base = DROPPED.load(Ordering::SeqCst);
    for (_, object) in made {
        link.release(object);
    }
    eventually("the instance is destroyed", || {
        DROPPED.load(Ordering::SeqCst) > base
    });
}
