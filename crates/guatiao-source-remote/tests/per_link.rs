// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A registry for each link: made once the peer passed the handshake,
//! kept while the link or a call of it runs.

extern crate alloc;

mod common;

use alloc::sync::Arc;
use core::panic::AssertUnwindSafe;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use core::time::Duration;
use std::io;
use std::panic::catch_unwind;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Condvar, Mutex};

use common::{described, eventually};
use greeter_kind::{Counter, CounterVtable};
use guatiao::library::kind::{LibraryParts, ProviderParts};
use guatiao::library::{Host, KindTable, LocalLibrary, Note, ProviderError, Registry, Source};
use guatiao_source_remote::transport::{Connect, Connection, memory};
use guatiao_source_remote::{LinkError, LinkOptions, PerLinkServer, RemoteSource, Server, Trust};

/// Shut until opened; `wait` returns once it is open.
#[derive(Default)]
struct Latch {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Latch {
    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.changed.wait(open).unwrap();
        }
    }
}

/// What the cores of one server did.
#[derive(Default)]
struct Cores {
    made: AtomicUsize,
    dropped: AtomicUsize,
    /// Set while the next `count` is to wait for `release`.
    hold: AtomicBool,
    waiting: AtomicBool,
    release: Latch,
    /// Set once every registry's source is to report its note.
    noting: AtomicBool,
}

/// What one link is served from: the `number`th made.
struct Core {
    number: usize,
    calls: AtomicUsize,
    cores: Arc<Cores>,
}

impl Counter for Core {
    fn count(&self) -> i64 {
        if self.cores.hold.swap(false, Ordering::SeqCst) {
            self.cores.waiting.store(true, Ordering::SeqCst);
            self.cores.release.wait();
        }
        let calls = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        (self.number * 100 + calls) as i64
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        self.cores.dropped.fetch_add(1, Ordering::SeqCst);
    }
}

static COUNTER: CounterVtable = CounterVtable::of::<Core>();

/// A source offering nothing, with a note once `noting` is set.
struct Noting(Arc<Cores>);

impl Source for Noting {
    fn list(&self, _host: Host) -> Result<Vec<guatiao::library::Candidate>, ProviderError> {
        Ok(Vec::new())
    }

    fn open(&self, _host: Host, _id: &str) -> Result<LocalLibrary<'static>, ProviderError> {
        unreachable!("nothing is listed")
    }

    fn notes(&self) -> Result<Vec<Note>, ProviderError> {
        Ok(if self.0.noting.load(Ordering::SeqCst) {
            vec![Note::new("core", "something changed")]
        } else {
            Vec::new()
        })
    }
}

/// A registry serving one new [`Core`] as the provider `core`.
fn registry(cores: &Arc<Cores>) -> Registry {
    let core = Arc::new(Core {
        number: cores.made.fetch_add(1, Ordering::SeqCst) + 1,
        calls: AtomicUsize::new(0),
        cores: Arc::clone(cores),
    });
    let provider = ProviderParts::builder("core")
        .kinds(&["counter"])
        .table(KindTable::new(
            "counter",
            (&raw const COUNTER).cast(),
            size_of::<CounterVtable>(),
        ))
        .ctx(Arc::as_ptr(&core).cast_mut().cast())
        .keep(core)
        .build();
    let mut registry = Registry::new("core", "1.0");
    let parts = Mutex::new(Some(LibraryParts::new("core", "1.0.0", vec![provider])));
    registry
        .register_local("core", |_| parts.lock().unwrap().take())
        .expect("registers")
        .loaded()
        .expect("loaded");
    registry
        .add_source("noting", Noting(Arc::clone(cores)))
        .expect("the source is added");
    registry
}

fn per_link(cores: &Arc<Cores>, options: LinkOptions) -> PerLinkServer {
    let cores = Arc::clone(cores);
    Server::for_each_link(
        move |_| Ok::<_, String>(registry(&cores)),
        described(),
        options,
    )
}

/// What the next serving answered.
fn answered(served: &Receiver<Result<(), String>>) -> Result<(), String> {
    served
        .recv_timeout(Duration::from_secs(10))
        .expect("a serving answers")
}

/// Connects to a server in this process, telling what each serving of it
/// answered.
struct Memory(PerLinkServer, Sender<Result<(), String>>);

impl Connect for Memory {
    fn connect(&self) -> io::Result<Connection> {
        let (host, device) = memory::pair();
        let (server, served) = (self.0.clone(), self.1.clone());
        std::thread::spawn(move || {
            let answer = match catch_unwind(AssertUnwindSafe(|| server.serve(device))) {
                Ok(Ok(_)) => Ok(()),
                Ok(Err(LinkError::Registry(why))) => Err(format!("no registry: {why}")),
                Ok(Err(e)) => Err(e.to_string()),
                Err(_) => Err("panicked".to_string()),
            };
            let _ = served.send(answer);
        });
        Ok(host)
    }

    fn describe(&self) -> String {
        "memory".to_string()
    }
}

/// A source over memory to `server`, and what the server's servings answer.
fn source(
    server: &PerLinkServer,
    options: LinkOptions,
) -> (RemoteSource, Receiver<Result<(), String>>) {
    let (tx, rx) = channel();
    let connect = Memory(server.clone(), tx);
    (RemoteSource::new(Box::new(connect), options), rx)
}

/// A host linked to `server`, its library open.
fn link(server: &PerLinkServer) -> (RemoteSource, Registry) {
    let (source, _) = source(server, LinkOptions::new(Trust::Local));
    let host = common::host(&source);
    (source, host)
}

fn count(host: &Registry) -> i64 {
    host.offers::<dyn Counter>()
        .next()
        .expect("offered")
        .shared()
        .expect("its instance")
        .count()
}

#[test]
fn each_link_is_served_from_a_registry_of_its_own() {
    let cores = Arc::new(Cores::default());
    let server = per_link(&cores, LinkOptions::new(Trust::Local));
    let (first_source, first) = link(&server);
    let (_second_source, second) = link(&server);
    assert_eq!(cores.made.load(Ordering::SeqCst), 2);
    assert_eq!(server.links(), 2);
    assert_eq!(server.links_holding(), 2);

    assert_eq!(count(&first), 101);
    assert_eq!(count(&first), 102);
    assert_eq!(count(&second), 201);
    assert_eq!(count(&first), 103);
    assert_eq!(cores.made.load(Ordering::SeqCst), 2, "once for each link");

    drop(first);
    first_source.disconnect();
    eventually("the first link's core is dropped", || {
        cores.dropped.load(Ordering::SeqCst) == 1
    });
    eventually("one link is left", || server.links() == 1);
    assert_eq!(count(&second), 202);

    server.end_links();
    eventually("the second link's core is dropped", || {
        cores.dropped.load(Ordering::SeqCst) == 2
    });
    assert_eq!(server.links(), 0);
}

/// Refused at the handshake: no registry is made.
fn refused_peer(server: PerLinkServer, client: LinkOptions, cores: &Arc<Cores>) {
    let (source, served) = source(&server, client);
    assert!(source.link().is_err());
    let why = answered(&served).expect_err("the handshake fails");
    assert!(!why.starts_with("no registry"), "{why}");
    assert_eq!(cores.made.load(Ordering::SeqCst), 0);
    eventually("no link is left", || server.links() == 0);
}

#[test]
fn a_peer_with_the_wrong_token_is_made_no_registry() {
    let cores = Arc::new(Cores::default());
    let server = per_link(&cores, LinkOptions::new(Trust::Local).token("right"));
    refused_peer(
        server,
        LinkOptions::new(Trust::Local).token("wrong"),
        &cores,
    );
}

#[cfg(feature = "tcp")]
#[test]
fn a_peer_with_the_wrong_key_is_made_no_registry() {
    let cores = Arc::new(Cores::default());
    let server = per_link(
        &cores,
        LinkOptions::new(Trust::Trusted).key(b"the right key"),
    );
    refused_peer(
        server,
        LinkOptions::new(Trust::Trusted).key(b"another key"),
        &cores,
    );
}

#[test]
fn a_registry_that_cannot_be_made_ends_the_link_and_keeps_its_reason_here() {
    let server = Server::for_each_link(
        |_| Err::<Registry, _>("the disk under /var/secret is full"),
        described(),
        LinkOptions::new(Trust::Local),
    );
    let (source, served) = source(&server, LinkOptions::new(Trust::Local));
    let mut host = Registry::new("host", "1.0");
    host.add_source("remote", source)
        .expect("the source is added");

    let refreshed = host.refresh();
    assert!(refreshed.loaded.is_empty(), "{refreshed:?}");
    let told = format!("{:?}", refreshed.refused);
    assert!(told.contains("could not serve this link"), "{told}");
    assert!(!told.contains("secret"), "{told}");

    assert_eq!(
        answered(&served).expect_err("no registry"),
        "no registry: the disk under /var/secret is full"
    );
    eventually("no link is left", || server.links() == 0);
}

#[test]
fn a_make_that_panics_ends_the_link() {
    let server = Server::for_each_link(
        |_| -> Result<Registry, String> { panic!("no core today") },
        described(),
        LinkOptions::new(Trust::Local),
    );
    let (source, served) = source(&server, LinkOptions::new(Trust::Local));
    let mut host = Registry::new("host", "1.0");
    host.add_source("remote", source)
        .expect("the source is added");

    let refreshed = host.refresh();
    assert!(refreshed.loaded.is_empty(), "{refreshed:?}");
    assert!(!refreshed.refused.is_empty(), "{refreshed:?}");
    assert_eq!(answered(&served), Err("panicked".to_string()));
    eventually("no link is left", || server.links() == 0);
}

#[test]
fn a_slow_make_holds_up_no_other_link() {
    let cores = Arc::new(Cores::default());
    let slow = Arc::new(Latch::default());
    let making = Arc::new(AtomicUsize::new(0));
    let server = {
        let (cores, slow, making) = (cores.clone(), slow.clone(), Arc::clone(&making));
        Server::for_each_link(
            move |_| {
                if making.fetch_add(1, Ordering::SeqCst) == 0 {
                    slow.wait();
                }
                Ok::<_, String>(registry(&cores))
            },
            described(),
            LinkOptions::new(Trust::Local),
        )
    };
    let waiting = {
        let server = server.clone();
        std::thread::spawn(move || {
            let (source, host) = link(&server);
            let count = count(&host);
            (source, count)
        })
    };
    eventually("the first registry is being made", || {
        making.load(Ordering::SeqCst) == 1
    });

    let (_source, other) = link(&server);
    assert_eq!(count(&other), 101);
    assert_eq!(server.links(), 2);
    assert!(!waiting.is_finished(), "its registry is still being made");

    slow.open();
    let (_first, count) = waiting.join().expect("served once made");
    assert_eq!(count, 201);
}

#[test]
fn a_registry_lives_until_no_call_of_its_link_runs() {
    let cores = Arc::new(Cores::default());
    let server = per_link(&cores, LinkOptions::new(Trust::Local));
    let (_source, host) = link(&server);
    let counter = host
        .offers::<dyn Counter>()
        .next()
        .expect("offered")
        .shared()
        .expect("its instance");

    cores.hold.store(true, Ordering::SeqCst);
    let call = std::thread::spawn(move || counter.count());
    eventually("the call runs", || cores.waiting.load(Ordering::SeqCst));

    server.end_links();
    // The host's side is told at once; the call still runs here. `count`
    // has no error to answer, so the host's proxy panics.
    call.join().expect_err("the link ended under the call");
    assert_eq!(server.links(), 0);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(cores.dropped.load(Ordering::SeqCst), 0, "a call runs");

    cores.release.open();
    eventually("the registry is dropped once the call returns", || {
        cores.dropped.load(Ordering::SeqCst) == 1
    });
}

#[test]
fn refresh_answers_for_every_link() {
    let cores = Arc::new(Cores::default());
    let server = per_link(&cores, LinkOptions::new(Trust::Local));
    let _first = link(&server);
    let _second = link(&server);
    assert!(server.refresh().notes.is_empty());

    cores.noting.store(true, Ordering::SeqCst);
    assert_eq!(server.refresh().notes.len(), 2, "one from each registry");
}
