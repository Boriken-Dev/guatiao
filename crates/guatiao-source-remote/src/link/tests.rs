// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A link over memory to a scripted side: one whose answers panic, one
//! whose pool threads are slow to finish.

use alloc::sync::Arc;
use core::time::Duration;
use std::path::Path;
use std::sync::{Condvar, Mutex};
use std::time::Instant;

use guatiao::Value;
use guatiao::library::ProviderError;
use guatiao::library::kind::{Answer, Arg, KindDescription, RawObject, Serve, ServedTable};
use guatiao::{Alloc, Status};
use guatiao_libffi::Libffi;

use super::pool::Point;
use super::{Handler, Inner, Link, LinkError, LinkOptions, Nothing, Proxies, Setup, Table};
use crate::lock;
use crate::protocol::{Frame, ProtocolError, Target, Trust, WIRE_HASH};
use crate::transport::memory;

/// A side whose catalog and libraries panic when asked for.
struct Panicking;

impl Handler for Panicking {
    fn list(&self, _link: &Arc<Inner>) -> Result<Value, ProviderError> {
        panic!("a catalog that panics");
    }

    fn open(&self, _link: &Arc<Inner>, _library: &str, _stamp: &str) -> Result<(), ProviderError> {
        panic!("a library that panics");
    }

    fn table(&self, _link: &Arc<Inner>, _id: u64) -> Option<Arc<dyn Table>> {
        panic!("a table that panics");
    }
}

/// The example greeter kind, as the peer's tables would carry it.
fn greeter() -> KindDescription {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/greeter_kind/include/greeter_kind.kinds.json");
    let text = std::fs::read_to_string(path).unwrap();
    KindDescription::document_json(&text)
        .unwrap()
        .into_iter()
        .find(|k| k.name() == "greeter")
        .expect("the greeter kind")
}

fn setup(handler: Arc<dyn Handler>) -> Setup {
    Setup {
        handler,
        proxies: Proxies::new(),
        kinds: Arc::default(),
        name: "link-test".to_string(),
    }
}

/// A host's link to a side served by `handler`, running at most
/// `max_calls` calls, and that side's own end.
fn served(handler: Arc<dyn Handler>, max_calls: usize) -> (Link, Link) {
    let (host, device) = memory::pair();
    let options = LinkOptions::new(Trust::Local)
        .max_calls(max_calls)
        .timeout(Some(Duration::from_secs(5)));
    let theirs = options.clone();
    let served = std::thread::spawn(move || Link::server(device, &theirs, setup(handler)));
    let link = Link::client(host, &options, setup(Arc::new(Nothing))).expect("links");
    let server = served.join().unwrap().expect("serves");
    (link, server)
}

/// A host's link to a `Panicking` side running at most `max_calls` calls.
fn panicking(max_calls: usize) -> Link {
    let (link, server) = served(Arc::new(Panicking), max_calls);
    // The serving end lives as long as the link it answers on.
    std::thread::spawn(move || {
        while server.alive() {
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    link
}

#[test]
fn a_call_that_panics_on_the_peer_is_answered_internal_and_its_place_given_back() {
    let link = panicking(2);
    // More than the peer's places, one after another: each panics, and
    // none may leave its place taken or its caller waiting for the timeout.
    for _ in 0..5 {
        let started = Instant::now();
        let e = link.list().expect_err("the catalog panicked");
        assert_eq!(e.status, Status::GUATIAO_ERR_INTERNAL, "{e:?}");
        assert!(e.message().contains("a catalog that panics"), "{e:?}");
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "answered by the timeout"
        );
        let e = link.open("shapes", "1").expect_err("the library panicked");
        assert_eq!(e.status, Status::GUATIAO_ERR_INTERNAL, "{e:?}");
    }
    assert!(link.alive(), "{}", link.why());
}

#[test]
fn a_call_on_a_table_that_panics_is_answered_internal_and_the_next_one_runs() {
    let link = panicking(2);
    let kind = greeter();
    let slot = kind
        .slots()
        .iter()
        .position(|s| s.name() == "greet")
        .expect("a greet slot");
    for _ in 0..5 {
        let started = Instant::now();
        let e = link
            .inner()
            .call(Target::Table(1), &kind, slot, vec![Arg::Str("world")])
            .expect_err("the table panicked");
        assert_eq!(e.status, Status::GUATIAO_ERR_INTERNAL, "{e:?}");
        assert!(e.message().contains("a table that panics"), "{e:?}");
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "answered by the timeout"
        );
    }
    assert!(link.alive(), "{}", link.why());
}

/// Holds a pool thread that has finished a job, before it waits for the
/// next, until the pool has placed or refused a job beyond those already
/// run, or `let_go` is called.
#[derive(Default)]
struct Slow {
    seen: Mutex<Seen>,
    moved: Condvar,
}

#[derive(Default)]
struct Seen {
    /// Jobs the pool has placed or refused.
    handed: u32,
    /// Jobs a pool thread has finished.
    ran: u32,
    /// Hold no more.
    let_go: bool,
}

impl Slow {
    fn at(&self, point: Point) {
        let mut seen = lock(&self.seen);
        match point {
            Point::Handed => {
                seen.handed += 1;
                self.moved.notify_all();
            }
            Point::Ran => {
                seen.ran += 1;
                // The next job may be placed before this thread gets here:
                // then it is queued for this thread, which must not wait.
                let _held = self
                    .moved
                    .wait_timeout_while(seen, Duration::from_secs(10), |s| {
                        s.handed <= s.ran && !s.let_go
                    });
            }
            _ => {}
        }
    }

    fn let_go(&self) {
        lock(&self.seen).let_go = true;
        self.moved.notify_all();
    }
}

#[test]
fn a_peer_waiting_for_each_answer_is_never_refused_busy_by_a_thread_slow_to_finish() {
    // One call at a time, and its thread is still finishing when the next
    // request arrives: the peer kept to `max_calls`, so it is not refused.
    let (link, server) = served(Arc::new(Nothing), 1);
    let slow = Arc::new(Slow::default());
    let at = Arc::clone(&slow);
    server
        .inner()
        .pool
        .set_hook(Arc::new(move |point| at.at(point)));
    let kind = greeter();
    let slot = kind
        .slots()
        .iter()
        .position(|s| s.name() == "greet")
        .expect("a greet slot");
    for _ in 0..3 {
        let e = link.list().expect_err("this side serves nothing");
        assert_eq!(e.status, Status::GUATIAO_ERR_UNSUPPORTED, "{}", e.message());
        let e = link
            .open("shapes", "1")
            .expect_err("this side serves nothing");
        assert_eq!(e.status, Status::GUATIAO_ERR_UNSUPPORTED, "{}", e.message());
        let e = link
            .inner()
            .call(Target::Table(1), &kind, slot, vec![Arg::Str("world")])
            .expect_err("this side has no tables");
        assert_eq!(e.status, Status::GUATIAO_ERR_NOT_FOUND, "{}", e.message());
    }
    slow.let_go();
    assert!(link.alive(), "{}", link.why());
}

/// A reader whose read-ahead cannot be set, as a wrapper that did not
/// forward the call to a message transport would answer.
struct Unforwarded;

impl crate::transport::FrameRead for Unforwarded {
    fn read_frame(&mut self, _buf: &mut Vec<u8>, _max: usize) -> std::io::Result<bool> {
        Ok(false)
    }

    fn set_timeout(&mut self, _timeout: Option<Duration>) -> std::io::Result<()> {
        Ok(())
    }

    fn set_read_ahead(&mut self, _frames: usize) -> std::io::Result<()> {
        Err(std::io::Error::other("not forwarded"))
    }
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "must forward it")]
fn a_reader_that_does_not_forward_read_ahead_trips_the_assertion() {
    super::raise_read_ahead(&mut Unforwarded);
}

#[test]
fn a_reader_with_no_read_ahead_to_set_is_left_alone() {
    struct Plain;
    impl crate::transport::FrameRead for Plain {
        fn read_frame(&mut self, _buf: &mut Vec<u8>, _max: usize) -> std::io::Result<bool> {
            Ok(false)
        }
        fn set_timeout(&mut self, _timeout: Option<Duration>) -> std::io::Result<()> {
            Ok(())
        }
    }
    super::raise_read_ahead(&mut Plain);
}

/// Two object kinds and one handing over the first and lending the second.
fn trays() -> Vec<Arc<KindDescription>> {
    let tray = |name: &str, hash: u32| {
        serde_json::json!({"name": name, "floor_hash": hash, "object": true,
            "generations": [77], "slots": [
                {"name": "base", "required": true, "fallible": false, "args": [],
                 "answer": {"type": "i64"}},
                {"name": "more", "required": false, "fallible": false, "since": 1,
                 "args": [], "answer": {"type": "i64"}}]})
    };
    let object = |name: &str, pass: &str| serde_json::json!({"name": name, "type": "object", "kind": name, "pass": pass});
    let document = serde_json::json!({"kinds": [
        tray("handed", 6),
        tray("lent", 7),
        {"name": "stand", "floor_hash": 8, "object": false, "slots": [
            {"name": "hold", "required": true, "fallible": true,
             "args": [object("handed", "taken"), object("lent", "lent")]}]},
    ]});
    KindDescription::document_json(&document.to_string())
        .expect("the kinds")
        .into_iter()
        .map(Arc::new)
        .collect()
}

/// Counts the objects let go.
#[derive(Default)]
struct Counted(Mutex<u32>);

impl Serve for Counted {
    fn call(
        &self,
        _ctx: usize,
        _kind: &KindDescription,
        _slot: usize,
        _args: Vec<Arg<'_>>,
    ) -> Result<Answer, ProviderError> {
        Ok(Answer::Int(0))
    }

    fn destroy(&self, _ctx: usize) {
        *lock(&self.0) += 1;
    }
}

fn object_of(kind: &Arc<KindDescription>, serve: &Arc<Counted>) -> (ServedTable, RawObject) {
    let table = ServedTable::new(
        Arc::clone(kind),
        |_| true,
        Arc::clone(serve) as Arc<dyn Serve>,
        &Libffi,
    )
    .expect("a table");
    let object = table.object(1).expect("an object kind");
    (table, object)
}

#[test]
fn an_object_handed_beside_a_lent_one_that_is_refused_is_let_go() {
    let kinds = trays();
    let handed = Arc::new(Counted::default());
    let (_table, first) = object_of(&kinds[0], &handed);
    // Lent as the kind `lent`, and of another kind's table.
    let other = Arc::new(Counted::default());
    let (_other, wrong) = object_of(&kinds[0], &other);
    // Dropped before the tables: what it still held would be let go first.
    let link = panicking(2);
    let mut known = crate::Kinds::new();
    for kind in &kinds {
        known.add((**kind).clone()).expect("added");
    }
    link.inner().set_kinds(Arc::new(known));
    let e = link
        .inner()
        .call(
            Target::Table(1),
            &kinds[2],
            0,
            vec![Arg::Object(first), Arg::LentObject(wrong.lend())],
        )
        .expect_err("another kind's table");
    assert_eq!(e.status, Status::GUATIAO_ERR_WRONG_KIND, "{e:?}");
    assert_eq!(*lock(&handed.0), 1, "the handed object is dropped");
    assert_eq!(*lock(&other.0), 0, "the lent one stays its owner's");
    assert!(link.alive(), "{}", link.why());
}

#[test]
fn a_peers_count_of_generations_makes_no_more_tables_than_the_kind_has() {
    let link = panicking(2);
    let kinds = trays();
    let proxies = Proxies::new();
    for count in (1..40).chain([u64::MAX]) {
        let object = proxies
            .object(&kinds[0], link.inner(), count, count, true)
            .expect("a handle");
        drop(object);
    }
    assert_eq!(proxies.tables(), 2, "one a generation");
}

/// Options stating `wire`, or none.
fn stating(wire: Option<u32>) -> Value {
    let mut options = guatiao::Map::new();
    if let Some(wire) = wire {
        options.set("wire", wire);
    }
    Value::from(options)
}

fn stated(wire: Option<u32>) -> String {
    wire.map_or("not stated".to_string(), |w| format!("{w:#010x}"))
}

#[test]
fn a_client_of_another_wire_is_refused_before_anything_else_is_judged() {
    for wire in [Some(7), None] {
        let (mut host, device) = memory::pair();
        let served = std::thread::spawn(move || {
            let options = LinkOptions::new(Trust::Local);
            Link::server(device, &options, setup(Arc::new(Nothing))).map(|_| ())
        });
        // Another trust level too: the wire is what it is told.
        super::write_frame(
            &mut *host.writer,
            &Frame::Hello {
                trust: Trust::Secure,
                nonce: [0; 16],
                options: stating(wire),
            },
        )
        .expect("sent");
        let mut buf = Vec::new();
        assert!(host.reader.read_frame(&mut buf, 1 << 16).expect("read"));
        let Ok(Frame::Goodbye { status, message }) = Frame::decode(&buf, Alloc::rust()) else {
            panic!("not refused");
        };
        assert_eq!(Status::from(status), Status::GUATIAO_ERR_UNSUPPORTED);
        let words = format!(
            "the client's wire hash is {}, the server's {}: build both ends from one revision of guatiao",
            stated(wire),
            stated(Some(WIRE_HASH))
        );
        assert_eq!(message, words);
        let why = served.join().unwrap().expect_err("refused").to_string();
        assert!(why.contains(&words), "{why}");
    }
}

#[test]
fn a_server_of_another_wire_is_refused_by_the_client() {
    for wire in [Some(7), None] {
        let (host, mut device) = memory::pair();
        let answered = std::thread::spawn(move || {
            let mut buf = Vec::new();
            assert!(device.reader.read_frame(&mut buf, 1 << 16).expect("read"));
            assert!(matches!(
                Frame::decode(&buf, Alloc::rust()),
                Ok(Frame::Hello { .. })
            ));
            super::write_frame(
                &mut *device.writer,
                &Frame::Welcome {
                    nonce: [0; 16],
                    proof: &[],
                    options: stating(wire),
                },
            )
            .expect("sent");
        });
        let options = LinkOptions::new(Trust::Local);
        let e = Link::client(host, &options, setup(Arc::new(Nothing))).expect_err("refused");
        answered.join().unwrap();
        assert!(
            matches!(&e, LinkError::Protocol(ProtocolError::OtherWire { client: Some(WIRE_HASH), server })
                if *server == wire),
            "{e:?}"
        );
        assert!(e.to_string().contains(&stated(wire)), "{e}");
    }
}
