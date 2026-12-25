// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The edges of INSTANTIATE: a link ending destroys what it built, a
//! configuration past the peer's frame is refused here and leaves the link
//! alone, a slow create blocks no other link, and a provider that keeps no
//! default instance answers no call of its tables.

extern crate alloc;

mod common;

use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use core::time::Duration;
use std::sync::mpsc;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use common::{Memory, described, eventually};
use greeter_kind::Greeter;
use guatiao::library::{ProviderError, Registry};
use guatiao::value::convert::{FromValue, MapError};
use guatiao::{Alloc, Map, Status, Value};
use guatiao_source_remote::protocol::catalog::Catalog;
use guatiao_source_remote::protocol::{self, Frame, Target};
use guatiao_source_remote::transport::{Connection, memory};
use guatiao_source_remote::{Link, LinkOptions, RemoteSource, Server, Trust};

static DROPPED: AtomicUsize = AtomicUsize::new(0);
static IN_CREATE: AtomicBool = AtomicBool::new(false);
static RELEASE: AtomicBool = AtomicBool::new(false);

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// A provider with no default instance, counting the instances let go.
#[derive(guatiao::Schema, guatiao::FromValue, guatiao::Provider)]
#[provider(Greeter, config)]
pub struct Idle {
    #[allow(dead_code)]
    word: String,
}

impl Drop for Idle {
    fn drop(&mut self) {
        DROPPED.fetch_add(1, Ordering::SeqCst);
    }
}

impl Greeter for Idle {
    fn greet(&self, _: &str) -> Result<Map, ProviderError> {
        Ok(Map::new())
    }
}

/// A provider whose create waits until the test says go.
#[derive(guatiao::Schema, guatiao::Provider)]
#[provider(Greeter, config)]
pub struct Slow {
    #[allow(dead_code)]
    word: String,
}

impl FromValue for Slow {
    fn from_value(_: &Value) -> Result<Slow, MapError> {
        IN_CREATE.store(true, Ordering::SeqCst);
        let started = Instant::now();
        while !RELEASE.load(Ordering::SeqCst) && started.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(Slow {
            word: String::new(),
        })
    }
}

impl Greeter for Slow {
    fn greet(&self, _: &str) -> Result<Map, ProviderError> {
        Ok(Map::new())
    }
}

guatiao::local_providers!(id = "idlers", version = "1.0.0", providers = [Idle, Slow]);

fn server(options: LinkOptions) -> Server {
    let mut registry = Registry::new("server", "1.0");
    registry
        .register_local("idlers", library)
        .expect("registers")
        .loaded()
        .expect("loaded");
    Server::new(registry, described(), options)
}

fn config(word: &str) -> Value {
    let mut map = Map::new();
    map.set("word", word);
    Value::from(map)
}

/// A link to `server`, with the library opened: the table of provider `id`.
fn linked(server: &Server, id: &str) -> (RemoteSource, alloc::sync::Arc<Link>, u64) {
    let source = RemoteSource::new(
        Box::new(Memory(server.clone())),
        LinkOptions::new(Trust::Local),
    );
    let link = source.link().expect("connected");
    let catalog = Catalog::from_value(&link.list().expect("listed")).expect("a catalog");
    let library = &catalog.libraries[0];
    link.open(&library.id, &library.stamp).expect("opened");
    let table = library
        .providers
        .iter()
        .find(|p| p.id.ends_with(id))
        .expect("the provider is listed")
        .tables[0]
        .table;
    (source, link, table)
}

#[test]
fn ending_a_link_destroys_the_instances_it_built() {
    let _g = alone();
    let server = server(LinkOptions::new(Trust::Local));
    let (source, link, table) = linked(&server, "idle");
    let base = DROPPED.load(Ordering::SeqCst);
    link.instantiate(table, &config("one")).expect("built");
    link.instantiate(table, &config("two")).expect("built");
    assert_eq!(DROPPED.load(Ordering::SeqCst), base, "held while linked");
    link.end();
    drop(source);
    eventually("the instances go with the link", || {
        DROPPED.load(Ordering::SeqCst) == base + 2
    });
}

#[test]
fn a_configuration_past_the_peers_frame_is_refused_here_and_the_link_lives() {
    let _g = alone();
    let server = server(LinkOptions::new(Trust::Local).max_frame(64 << 10));
    let (_source, link, table) = linked(&server, "idle");
    let big = config(&"x".repeat(100_000));
    let refused = link
        .instantiate(table, &big)
        .expect_err("larger than a frame");
    assert!(
        !refused.message().is_empty() && refused.status != Status::GUATIAO_ERR_GONE,
        "{refused:?}"
    );
    assert!(link.alive(), "the peer was never sent it");
    link.list().expect("the link still answers");
    link.instantiate(table, &config("fits"))
        .expect("and builds");
}

#[test]
fn a_slow_create_blocks_no_other_link() {
    let _g = alone();
    IN_CREATE.store(false, Ordering::SeqCst);
    RELEASE.store(false, Ordering::SeqCst);
    let server = server(LinkOptions::new(Trust::Local));
    let (_source, link, table) = linked(&server, "slow");
    let building = std::thread::spawn(move || link.instantiate(table, &config("slow")));
    eventually("the create is running", || IN_CREATE.load(Ordering::SeqCst));

    // Another link lists and opens while that create is still going.
    let (tx, rx) = mpsc::channel();
    let other = server.clone();
    std::thread::spawn(move || {
        let (_source, _link, _table) = linked(&other, "idle");
        let _ = tx.send(());
    });
    let others = rx.recv_timeout(Duration::from_secs(3));
    RELEASE.store(true, Ordering::SeqCst);
    building.join().expect("ran").expect("built in the end");
    assert!(others.is_ok(), "another link waited for the create");
}

fn send(conn: &mut Connection, frame: Frame<'_>) {
    let mut out = Vec::new();
    frame.encode(&mut out, usize::MAX).expect("encodes");
    conn.writer.write_frame(&out).expect("written");
}

fn reply(conn: &mut Connection) -> (u32, Vec<u8>) {
    let mut buf = Vec::new();
    assert!(conn.reader.read_frame(&mut buf, 1 << 20).expect("read"));
    match Frame::decode(&buf, Alloc::rust()).expect("a frame") {
        Frame::Reply { status, body, .. } => (status, body.to_vec()),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_provider_with_no_default_instance_answers_no_call_of_its_tables() {
    let _g = alone();
    let server = server(LinkOptions::new(Trust::Local));
    let (mut host, device) = memory::pair();
    let serving = server.clone();
    std::thread::spawn(move || {
        let _ = serving.serve(device);
    });
    let mut options = Map::new();
    options.set("max_frame", 1_048_576i64);
    options.set("max_calls", 8i64);
    options.set("wire", protocol::WIRE_HASH);
    send(
        &mut host,
        Frame::Hello {
            trust: Trust::Local,
            nonce: [0; 16],
            options: Value::from(options),
        },
    );
    let mut welcome = Vec::new();
    assert!(host.reader.read_frame(&mut welcome, 1 << 20).expect("read"));
    assert!(matches!(
        Frame::decode(&welcome, Alloc::rust()),
        Ok(Frame::Welcome { .. })
    ));
    send(&mut host, Frame::List { call: 1 });
    let (status, body) = reply(&mut host);
    assert_eq!(status, 0);
    let catalog = Catalog::from_value(&protocol::catalog_of(&body, Alloc::rust()).expect("value"))
        .expect("a catalog");
    let library = &catalog.libraries[0];
    send(
        &mut host,
        Frame::Open {
            call: 2,
            library: &library.id,
            stamp: &library.stamp,
        },
    );
    assert_eq!(reply(&mut host).0, 0);
    let idle = library
        .providers
        .iter()
        .find(|p| p.id.ends_with("idle"))
        .expect("listed");
    assert!(idle.only_instances);
    send(
        &mut host,
        Frame::Call {
            call: 3,
            parent: 0,
            target: Target::Table(idle.tables[0].table),
            slot: 0,
            args: &[3, b'a', b'n', b'a'],
        },
    );
    let (status, body) = reply(&mut host);
    assert_eq!(status, u32::from(Status::GUATIAO_ERR_NULL));
    // A derived shim refuses a null instance with the same status: the words
    // show the server refused before the table was reached.
    let words = protocol::refusal_words(&body).expect("words");
    assert!(words.contains("build one with INSTANTIATE"), "{words}");
}
