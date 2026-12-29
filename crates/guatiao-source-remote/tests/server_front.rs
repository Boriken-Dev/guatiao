// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `guatiao-remote-server` facing many connections: waiting handshakes are
//! seated by source address so a newcomer takes the seat of a silent one,
//! one address cannot shut out another, and a source the access control list
//! denies is reported once, not once per connection.

#![cfg(feature = "tcp")]

mod common;

use core::net::{Ipv4Addr, SocketAddr};
use core::time::Duration;
use std::io::{self, ErrorKind, Read};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use common::procs;
use guatiao::library::Registry;
use guatiao::value::convert::TryAsRef;
use guatiao_source_remote::transport::tcp::{TcpConnect, from_stream};
use guatiao_source_remote::transport::{Connect, Connection};
use guatiao_source_remote::{LinkOptions, RemoteSource, Trust};

const KEY: &[u8] = b"server-front-key";

/// Kills the server however the test ends.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Starts a trusted server on a loopback port with `args` added; answers
/// it, its output and its port.
fn start(name: &str, args: &[&str]) -> (Running, Receiver<String>, u16) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let key = dir.join("link.key");
    std::fs::write(&key, KEY).unwrap();
    let (child, lines) = procs::start(
        Command::new(env!("CARGO_BIN_EXE_guatiao-remote-server"))
            .args(["--listen", "tcp://127.0.0.1:0", "--security", "none"])
            .arg("--key-file")
            .arg(&key)
            .args(args),
    );
    let child = Running(child);
    let first = lines
        .recv_timeout(procs::DEADLINE)
        .expect("the server says where it serves");
    let port = first
        .split("serving tcp://127.0.0.1:")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|p| p.parse().ok())
        .unwrap_or_else(|| panic!("no port in `{first}`"));
    (child, lines, port)
}

/// Whether the server closed `conn` without answering, within `within`.
fn closed_unread(conn: &mut TcpStream, within: Duration) -> bool {
    conn.set_read_timeout(Some(within)).unwrap();
    let mut byte = [0u8; 1];
    match conn.read(&mut byte) {
        Ok(0) => true,
        Ok(_) => false,
        Err(e) => matches!(
            e.kind(),
            ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
        ),
    }
}

/// What the server printed within `wait`.
fn said(lines: &Receiver<String>, wait: Duration) -> Vec<String> {
    let until = Instant::now() + wait;
    let mut out = Vec::new();
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        match lines.recv_timeout(left) {
            Ok(line) => out.push(line),
            Err(_) => break,
        }
    }
    out
}

/// Connects to `127.0.0.1:port` bound locally to `local`.
fn connect_from(local: Ipv4Addr, port: u16) -> io::Result<TcpStream> {
    let socket = socket2::Socket::new(
        socket2::Domain::IPV4,
        socket2::Type::STREAM,
        Some(socket2::Protocol::TCP),
    )?;
    socket.bind(&SocketAddr::from((local, 0)).into())?;
    socket.connect(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)).into())?;
    Ok(TcpStream::from(socket))
}

/// Connects to `127.0.0.1:port` from a chosen local loopback address.
struct TcpFrom {
    local: Ipv4Addr,
    port: u16,
}

impl Connect for TcpFrom {
    fn connect(&self) -> io::Result<Connection> {
        from_stream(connect_from(self.local, self.port)?)
    }

    fn describe(&self) -> String {
        format!("tcp 127.0.0.1:{} from {}", self.port, self.local)
    }
}

/// Links through `connect`, calls the greeter and checks its answer.
fn greet_over(connect: Box<dyn Connect>) {
    let source = RemoteSource::new(
        connect,
        LinkOptions::new(Trust::Trusted)
            .key(KEY)
            .handshake_timeout(Duration::from_secs(5)),
    );
    let mut registry = Registry::new("host", "1.0");
    registry.add_source("remote", source).unwrap();
    let refreshed = registry.refresh();
    assert!(refreshed.refused.is_empty(), "{refreshed:?}");
    assert!(!refreshed.loaded.is_empty(), "{refreshed:?}");
    let greeter = registry
        .offer::<dyn greeter_kind::Greeter>("derived_greeter_hello")
        .expect("the greeter")
        .unwrap()
        .shared()
        .unwrap();
    let answer = greeter.greet("ana").unwrap();
    let greeting = answer.get("greeting").and_then(TryAsRef::<str>::try_as_ref);
    assert_eq!(greeting, Some("hello, ana"));
}

#[test]
fn when_handshakes_are_full_a_newcomer_is_served_and_the_silent_one_is_closed() {
    let Some(derived) = procs::library("derived_greeter") else {
        panic!("derived_greeter is not built: `cargo build -p derived_greeter` first");
    };
    let kinds = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/greeter_kind/include/greeter_kind.kinds.json");
    let (_server, lines, port) = start(
        "handshake_bound",
        &[
            "--range",
            "127.0.0.1/32",
            "--max-handshakes",
            "1",
            "--kinds",
            kinds.to_str().unwrap(),
            "--load",
            derived.to_str().unwrap(),
        ],
    );
    // A connection that never says HELLO holds the one handshake seat until a
    // newcomer takes it.
    let mut silent = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let silent_port = silent.local_addr().unwrap().port();
    // Wait briefly so the server has accepted and seated `silent` first.
    std::thread::sleep(Duration::from_millis(50));

    // With total 1, the newcomer is served and `silent` gives up its seat.
    greet_over(Box::new(TcpConnect::new(&format!("127.0.0.1:{port}"))));
    assert!(
        closed_unread(&mut silent, Duration::from_secs(5)),
        "the silent connection kept its seat past the newcomer"
    );
    let printed = said(&lines, Duration::from_millis(500));
    let expected =
        format!("ended waiting handshake from tcp 127.0.0.1:{silent_port} for a newcomer");
    assert!(
        printed.iter().any(|l| l.contains(&expected)),
        "expected `{expected}` in {printed:?}"
    );
    assert!(
        !printed.iter().any(|l| l.contains("was refused")),
        "an ended waiting connection must not also log a refusal: {printed:?}"
    );
}

#[test]
fn with_one_address_full_another_address_still_links() {
    let Some(derived) = procs::library("derived_greeter") else {
        panic!("derived_greeter is not built: `cargo build -p derived_greeter` first");
    };
    let other = Ipv4Addr::new(127, 0, 0, 2);
    if std::net::TcpListener::bind((other, 0)).is_err() {
        eprintln!("skipped: this machine does not route 127.0.0.2 on loopback");
        return;
    }
    let kinds = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/greeter_kind/include/greeter_kind.kinds.json");
    let (_server, _lines, port) = start(
        "handshake_by_address",
        &[
            "--range",
            "127.0.0.0/8",
            "--max-handshakes",
            "2",
            "--max-handshakes-of-an-address",
            "1",
            "--kinds",
            kinds.to_str().unwrap(),
            "--load",
            derived.to_str().unwrap(),
        ],
    );
    // Two silent connections from 127.0.0.1 equal the total, but one address
    // holds at most one seat: the first gives way to the second, leaving the
    // other seat free for 127.0.0.2.
    let mut first = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut second = TcpStream::connect(("127.0.0.1", port)).unwrap();

    greet_over(Box::new(TcpFrom { local: other, port }));
    assert!(
        closed_unread(&mut first, Duration::from_secs(5)),
        "the oldest silent connection of 127.0.0.1 was not ended"
    );

    // A seat is free again, yet 127.0.0.1 is still at its own bound.
    let _third = TcpStream::connect(("127.0.0.1", port)).unwrap();
    assert!(
        closed_unread(&mut second, Duration::from_secs(5)),
        "127.0.0.1 held more seats than one address may"
    );
}

#[test]
fn a_denied_source_is_reported_once_however_often_it_connects() {
    let (_server, lines, port) = start("denied_once", &["--range", "192.0.2.0/24"]);
    for _ in 0..5 {
        let mut conn = TcpStream::connect(("127.0.0.1", port)).unwrap();
        assert!(closed_unread(&mut conn, Duration::from_secs(5)));
    }
    let printed = said(&lines, Duration::from_millis(500));
    let reports = printed
        .iter()
        .filter(|l| l.contains("the access control list denies 127.0.0.1"))
        .count();
    assert_eq!(reports, 1, "{printed:?}");
}
