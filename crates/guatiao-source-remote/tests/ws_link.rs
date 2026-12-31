// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! WebSocket at the trusted level: calls and callbacks cross, a source's
//! configuration reaches it as `ws://`, and the key and the ranges gate
//! it as they do TCP.

#![cfg(feature = "ws")]

extern crate alloc;

mod common;

use core::time::Duration;
use std::io::Write as _;
use std::net::{TcpListener, TcpStream};

#[cfg(feature = "tls")]
use alloc::sync::Arc;
use common::Ear;
use coqui_transport_web::Limits;
use coqui_transport_web::websocket::{Answer, Channel, Frames, Taken};
use greeter_kind::Greeter;
use guatiao::Map;
use guatiao::library::Registry;
use guatiao_source_remote::transport::Connect as _;
use guatiao_source_remote::transport::tcp::Accepted;
#[cfg(feature = "tls")]
use guatiao_source_remote::transport::tls::{Identity, TlsConfig};
use guatiao_source_remote::transport::ws::{self, WsConnect, WsListen};
use guatiao_source_remote::{LinkOptions, RemoteSource, Server, Trust};

const KEY: &[u8] = b"test-key";

/// A server on loopback admitting `range`; answers its port.
fn listen(server: Server, range: &str) -> u16 {
    let listener = WsListen::bind("127.0.0.1:0", common::permit(&[range])).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        while let Ok(accepted) = listener.accept() {
            if let Accepted::Connection(conn) = accepted {
                let server = server.clone();
                std::thread::spawn(move || {
                    let _ = server.serve(conn);
                });
            }
        }
    });
    port
}

fn trusted_server(range: &str) -> u16 {
    listen(
        common::server(LinkOptions::new(Trust::Trusted).key(KEY)),
        range,
    )
}

fn refresh(source: RemoteSource) -> (Registry, Vec<String>) {
    let mut registry = Registry::new("host", "1.0");
    registry.add_source("remote", source).unwrap();
    let refreshed = registry.refresh();
    let refused = refreshed.refused.iter().map(|r| r.reason.clone()).collect();
    (registry, refused)
}

fn over_ws(port: u16, options: LinkOptions) -> RemoteSource {
    RemoteSource::new(
        Box::new(WsConnect::new(&format!("ws://127.0.0.1:{port}/remote"))),
        options,
    )
}

#[test]
fn calls_and_callbacks_cross_a_websocket() {
    let port = trusted_server("127.0.0.1");
    let (registry, refused) = refresh(over_ws(
        port,
        LinkOptions::new(Trust::Trusted)
            .key(KEY)
            .timeout(Some(Duration::from_secs(10))),
    ));
    assert!(refused.is_empty(), "{refused:?}");
    let greeter = registry
        .offers::<dyn Greeter>()
        .next()
        .unwrap()
        .shared()
        .unwrap();
    assert!(greeter.greet("ws").is_ok());
    let mut ear = Ear::new();
    greeter.greet_into("socket", &mut ear).unwrap();
    assert_eq!(*ear.heard.lock().unwrap(), ["hello, socket", "twice"]);
}

#[test]
fn a_configuration_names_a_websocket_peer() {
    let port = trusted_server("127.0.0.1");
    let mut config = Map::new();
    config.set("connect", format!("ws://127.0.0.1:{port}/").as_str());
    config.set("security", "none");
    config.set("key", "test-key");
    let (registry, refused) = refresh(common::from_config(&config).unwrap());
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(registry.offers::<dyn Greeter>().count(), 1);

    let mut mutual = config.clone();
    mutual.remove("security");
    let refused = common::from_config(&mutual).unwrap_err();
    assert!(refused.message().contains("carries no TLS"), "{refused:?}");
    let mut secure = Map::new();
    secure.set("connect", "wss://127.0.0.1:1/");
    secure.set("security", "none");
    secure.set("key", "k");
    let refused = common::from_config(&secure).unwrap_err();
    assert_eq!(refused.status, guatiao::Status::GUATIAO_ERR_BAD_VALUE);
    assert!(refused.message().contains("runs TLS"), "{refused:?}");
}

/// An address of this machine that is not loopback, if it has one.
fn lan_address() -> Option<core::net::IpAddr> {
    let probe = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    probe.connect("192.0.2.1:9").ok()?;
    let ip = probe.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// A plain WebSocket beyond loopback is a deliberate, named choice: off
/// by default at the listener, the connector and the configuration, and
/// listed by the source when it is on. Nothing here needs a network.
#[test]
fn a_plain_websocket_beyond_loopback_is_off_by_default_and_reported() {
    let refused = WsListen::bind("0.0.0.0:0", common::permit(&["0.0.0.0/0"])).unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
    assert!(
        refused.to_string().contains("plain_beyond_loopback"),
        "{refused}"
    );

    // A documentation address: the connector refuses it before it connects.
    let url = "ws://192.0.2.1:9/";
    let e = WsConnect::new(url).connect().unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied, "{e}");
    assert!(e.to_string().contains("plain_beyond_loopback"), "{e}");
    assert!(!WsConnect::new(url).plain_beyond_loopback());
    assert!(
        WsConnect::new(url)
            .beyond_loopback()
            .plain_beyond_loopback()
    );

    // A configuration names it, and the source lists it; one built from a
    // connector in Rust holds the connector, which its host asks.
    let mut config = Map::new();
    config.set("connect", url);
    config.set("security", "none");
    config.set("key", "test-key");
    let off = common::from_config(&config).unwrap();
    assert!(off.tls_differences().is_empty());
    let e = off.link().unwrap_err();
    assert!(
        e.message().contains("plain_beyond_loopback"),
        "{}",
        e.message()
    );
    config.set("plain_beyond_loopback", true);
    let on = common::from_config(&config).unwrap();
    let found = on.tls_differences();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "");
    assert_eq!(found[0].1.setting, "plain_beyond_loopback");
    assert_eq!(found[0].1.value, "true");
}

#[test]
#[cfg_attr(
    windows,
    ignore = "listens beyond loopback, which makes Windows' firewall ask the user"
)]
fn a_plain_websocket_listener_told_to_listens_beyond_loopback_and_says_so() {
    let listener =
        WsListen::bind_beyond_loopback("0.0.0.0:0", common::permit(&["0.0.0.0/0"])).unwrap();
    assert!(listener.plain_beyond_loopback());
}

/// The same over an address of this machine beyond loopback, which only a
/// machine with a network has. Without one this fails, saying so, unless
/// `GUATIAO_SKIP_LAN` names the choice to skip it.
#[test]
#[cfg_attr(
    windows,
    ignore = "listens beyond loopback, which makes Windows' firewall ask the user"
)]
fn a_plain_websocket_beyond_loopback_links_when_named() {
    let Some(ip) = lan_address() else {
        assert!(
            std::env::var_os("GUATIAO_SKIP_LAN").is_some(),
            "this machine has no address beyond loopback to link over: set GUATIAO_SKIP_LAN to skip this test"
        );
        eprintln!("SKIPPED (GUATIAO_SKIP_LAN): no address beyond loopback");
        return;
    };
    let listener =
        WsListen::bind_beyond_loopback("0.0.0.0:0", common::permit(&["0.0.0.0/0"])).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = common::server(LinkOptions::new(Trust::Trusted).key(KEY));
    std::thread::spawn(move || {
        while let Ok(accepted) = listener.accept() {
            if let Accepted::Connection(conn) = accepted {
                let server = server.clone();
                std::thread::spawn(move || {
                    let _ = server.serve(conn);
                });
            }
        }
    });
    let url = format!("ws://{ip}:{port}/");
    // Off by default, and the listener has no say in it.
    assert!(WsConnect::new(&url).connect().is_err());
    let mut config = Map::new();
    config.set("connect", url.as_str());
    config.set("security", "none");
    config.set("key", "test-key");
    config.set("plain_beyond_loopback", true);
    let (registry, refused) = refresh(common::from_config(&config).unwrap());
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(registry.offers::<dyn Greeter>().count(), 1);
}

/// A list rule that names the address a client came to cannot be decided
/// by a listener bound to a wildcard, which does not know it: the rule
/// refuses the client, as it does a TLS listener. `tcp://` decides it by
/// the accepted socket's address (the control); a rule naming the address
/// denies here, so the WebSocket refuses too, not permits for want of a
/// match.
#[test]
#[cfg_attr(
    windows,
    ignore = "listens beyond loopback, which makes Windows' firewall ask the user"
)]
fn a_wildcard_plain_websocket_listener_refuses_on_a_rule_naming_a_destination() {
    use guatiao_source_remote::acl::{Acl, Action, Rule};
    use guatiao_source_remote::transport::tcp::TcpListen;
    let mut deny = Rule::new(Action::Deny, "127.0.0.0/8".parse().unwrap());
    deny.destination = Some("127.0.0.1/32".parse().unwrap());
    let mut acl = Acl::default();
    acl.push(deny);
    acl.push(Rule::new(Action::Permit, "127.0.0.0/8".parse().unwrap()));

    // The control: TCP on a wildcard refuses a loopback client by the rule.
    let tcp = TcpListen::bind("0.0.0.0:0", acl.clone()).unwrap();
    let port = tcp.local_addr().unwrap().port();
    let _client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    assert!(matches!(tcp.accept().unwrap(), Accepted::Refused(_)));

    let ws = WsListen::bind_beyond_loopback("0.0.0.0:0", acl).unwrap();
    let port = ws.local_addr().unwrap().port();
    let _client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    assert!(matches!(ws.accept().unwrap(), Accepted::Refused(_)));
}

/// The server binary listens beyond loopback only when told, and says it
/// at start.
#[test]
#[cfg_attr(
    windows,
    ignore = "listens beyond loopback, which makes Windows' firewall ask the user"
)]
fn the_server_program_listens_beyond_loopback_only_when_told() {
    use common::procs;
    use std::process::Command;
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ws_beyond_loopback");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let key = dir.join("link.key");
    std::fs::write(&key, KEY).unwrap();
    let run = |extra: &[&str]| {
        let (child, lines) = procs::start(
            Command::new(env!("CARGO_BIN_EXE_guatiao-remote-server"))
                .args(["--listen", "ws://0.0.0.0:0", "--security", "none"])
                .args(["--range", "0.0.0.0/0"])
                .arg("--key-file")
                .arg(&key)
                .args(extra),
        );
        // It serves until killed, or ends refusing.
        let until = std::time::Instant::now() + Duration::from_secs(20);
        let mut said = Vec::new();
        while let Ok(line) =
            lines.recv_timeout(until.saturating_duration_since(std::time::Instant::now()))
        {
            let serving = line.contains("serving ws://");
            said.push(line);
            if serving {
                // The difference follows the serving line.
                while let Ok(more) = lines.recv_timeout(Duration::from_millis(500)) {
                    said.push(more);
                }
                break;
            }
        }
        let mut child = child;
        let _ = child.kill();
        let _ = child.wait();
        said.join("\n")
    };
    let default = run(&[]);
    assert!(default.contains("loopback"), "{default}");
    assert!(!default.contains("serving ws://"), "{default}");
    let named = run(&["--plain-beyond-loopback"]);
    assert!(named.contains("serving ws://"), "{named}");
    assert!(
        named.contains("differs from the modern profile: plain_beyond_loopback = true"),
        "{named}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_wrong_key_is_refused() {
    let port = trusted_server("127.0.0.1");
    let (registry, refused) = refresh(over_ws(
        port,
        LinkOptions::new(Trust::Trusted).key(b"other"),
    ));
    assert_eq!(registry.offers::<dyn Greeter>().count(), 0);
    assert!(
        refused
            .iter()
            .any(|r| r.contains("does not hold this link's key")),
        "{refused:?}"
    );
}

#[test]
fn ending_the_links_ends_one_still_in_its_upgrade() {
    let server = common::server(LinkOptions::new(Trust::Trusted).key(KEY));
    let listener = WsListen::bind("127.0.0.1:0", common::permit(&["127.0.0.1"])).unwrap();
    // Connected, and never sends its HTTP upgrade.
    let _silent = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let Accepted::Connection(conn) = listener.accept().unwrap() else {
        panic!("a permitted source");
    };
    let took = common::ended_in_handshake(&server, conn);
    assert!(took < Duration::from_secs(3), "{took:?}");
}

/// A closer cancels the upgrade under way: the peer's socket is closed at
/// once, not left open for the handshake's whole bound.
#[test]
fn a_closed_link_closes_the_socket_of_the_upgrade_it_cancelled() {
    use std::io::Read;
    let listener = WsListen::bind("127.0.0.1:0", common::permit(&["127.0.0.1"])).unwrap();
    let mut silent = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    silent
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    let Accepted::Connection(mut conn) = listener.accept().unwrap() else {
        panic!("a permitted source");
    };
    let closer = conn.closer.take().expect("a closer");
    let reading = std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let mut frame = Vec::new();
        let ended = conn.reader.read_frame(&mut frame, 1 << 10);
        (ended, started.elapsed())
    });
    std::thread::sleep(Duration::from_millis(300));
    let closed = std::time::Instant::now();
    closer();
    let (ended, _) = reading.join().unwrap();
    assert_eq!(
        ended.unwrap_err().kind(),
        std::io::ErrorKind::ConnectionAborted
    );
    // The socket goes with it: the silent peer reads the end of the stream.
    let mut byte = [0u8; 1];
    let n = silent.read(&mut byte);
    assert!(matches!(n, Ok(0) | Err(_)), "{n:?}");
    if let Err(e) = n {
        // A reset is an end too; a timeout is not.
        assert!(
            !matches!(
                e.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            ),
            "the socket stayed open: {e}"
        );
    }
    assert!(
        closed.elapsed() < Duration::from_secs(3),
        "{:?}",
        closed.elapsed()
    );
}

#[test]
fn a_peer_outside_the_ranges_is_turned_away() {
    let port = trusted_server("127.0.0.2");
    let (registry, refused) = refresh(over_ws(
        port,
        LinkOptions::new(Trust::Trusted)
            .key(KEY)
            .handshake_timeout(Duration::from_secs(2)),
    ));
    assert_eq!(registry.offers::<dyn Greeter>().count(), 0);
    assert!(!refused.is_empty());
}

/// A server whose reader is slow to hand over the PROOF: the channel reads
/// on, so the frames behind it are judged while the server still checks the
/// PROOF.
struct SlowAfterFirst {
    inner: Box<dyn guatiao_source_remote::transport::FrameRead>,
    reads: usize,
}

impl guatiao_source_remote::transport::FrameRead for SlowAfterFirst {
    fn read_frame(&mut self, buf: &mut Vec<u8>, max: usize) -> std::io::Result<bool> {
        let read = self.inner.read_frame(buf, max);
        self.reads += 1;
        if self.reads == 2 {
            std::thread::sleep(Duration::from_millis(400));
        }
        read
    }

    fn set_timeout(&mut self, timeout: Option<Duration>) -> std::io::Result<()> {
        self.inner.set_timeout(timeout)
    }

    fn set_max_frame(&mut self, bytes: usize) {
        self.inner.set_max_frame(bytes);
    }

    fn set_max_frame_after(&mut self, messages: usize, bytes: usize) -> bool {
        self.inner.set_max_frame_after(messages, bytes)
    }

    fn set_read_ahead(&mut self, frames: usize) -> std::io::Result<()> {
        self.inner.set_read_ahead(frames)
    }

    fn peer_id(&self) -> Option<String> {
        self.inner.peer_id()
    }
}

/// A client sends a large call right behind its PROOF, before the server
/// has read the PROOF: the server judges the PROOF small and what follows
/// large, so the call is served rather than ending the link.
#[test]
fn a_large_call_pipelined_right_behind_the_proof_is_served() {
    let server = common::server(LinkOptions::new(Trust::Trusted).key(KEY));
    let listener = WsListen::bind("127.0.0.1:0", common::permit(&["127.0.0.1"])).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        while let Ok(accepted) = listener.accept() {
            if let Accepted::Connection(mut conn) = accepted {
                conn.reader = Box::new(SlowAfterFirst {
                    inner: conn.reader,
                    reads: 0,
                });
                let server = server.clone();
                std::thread::spawn(move || {
                    let _ = server.serve(conn);
                });
            }
        }
    });
    let big = "x".repeat(1 << 20);
    let source = over_ws(
        port,
        LinkOptions::new(Trust::Trusted)
            .key(KEY)
            .timeout(Some(Duration::from_secs(10))),
    );
    let link = source.link().expect("the link is made");
    let _ = link.open(&big, "stamp");
    assert!(link.alive(), "the link survives: {}", link.why());
    link.ping().expect("and answers");
}

/// A client's writer that puts a large message where its second frame (the
/// PROOF) goes.
struct ProofReplaced {
    inner: Box<dyn guatiao_source_remote::transport::FrameWrite>,
    writes: usize,
}

impl guatiao_source_remote::transport::FrameWrite for ProofReplaced {
    fn write_frame(&mut self, frame: &[u8]) -> std::io::Result<()> {
        self.writes += 1;
        if self.writes == 2 {
            // The client may send past the handshake's bound only once it has
            // agreed a larger one, so the wrapper agrees it for this frame.
            self.inner.set_max_frame(64 << 20);
            let body = vec![0u8; 3 << 20];
            let mut big = u32::try_from(body.len()).unwrap().to_le_bytes().to_vec();
            big.extend_from_slice(&body);
            return self.inner.write_frame(&big);
        }
        self.inner.write_frame(frame)
    }

    fn set_timeout(&mut self, timeout: Option<Duration>) -> std::io::Result<()> {
        self.inner.set_timeout(timeout)
    }

    fn shutdown(&mut self) {
        self.inner.shutdown();
    }
}

struct SendsBigProof(WsConnect);

impl guatiao_source_remote::transport::Connect for SendsBigProof {
    fn connect(&self) -> std::io::Result<guatiao_source_remote::transport::Connection> {
        let mut conn = self.0.connect()?;
        conn.writer = Box::new(ProofReplaced {
            inner: conn.writer,
            writes: 0,
        });
        Ok(conn)
    }

    fn describe(&self) -> String {
        self.0.describe()
    }
}

/// A stranger puts a 3 MiB message where the PROOF goes: the channel judges
/// it at the handshake's 64 KiB (the staged bound), refusing it as it
/// arrives, not after buffering it under the full bound.
#[test]
fn a_large_message_in_the_proofs_place_is_refused_under_64_kib() {
    let server = common::server(LinkOptions::new(Trust::Trusted).key(KEY));
    let listener = WsListen::bind("127.0.0.1:0", common::permit(&["127.0.0.1"])).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (told, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(accepted) = listener.accept() {
            if let Accepted::Connection(conn) = accepted {
                let server = server.clone();
                let told = told.clone();
                std::thread::spawn(move || {
                    let _ = told.send(server.serve(conn).map(|_| ()).map_err(|e| format!("{e:?}")));
                });
            }
        }
    });
    let source = guatiao_source_remote::RemoteSource::new(
        Box::new(SendsBigProof(WsConnect::new(&format!(
            "ws://127.0.0.1:{port}/remote"
        )))),
        LinkOptions::new(Trust::Trusted)
            .key(KEY)
            .timeout(Some(Duration::from_secs(10))),
    );
    // The client returns once its PROOF is written; the server judges it.
    let _client = source.link();
    let why = heard
        .recv_timeout(Duration::from_secs(10))
        .unwrap()
        .expect_err("the server refuses it");
    assert!(
        why.contains("breaks the wire"),
        "refused by the channel ending at its bound (not read whole and found too large): {why}"
    );
}

/// A 1 MiB message sent in one burst with the upgrade is the first the
/// channel judges: under the handshake's bound, not coqui-transport-web's default.
#[test]
fn a_one_mib_first_message_sent_with_the_upgrade_is_refused() {
    use std::io::Write;
    let listener = WsListen::bind("127.0.0.1:0", common::permit(&["127.0.0.1"])).unwrap();
    let at = listener.local_addr().unwrap();
    let sending = std::thread::spawn(move || {
        let mut stream = std::net::TcpStream::connect(at).unwrap();
        let mut burst = format!(
            "GET /remote HTTP/1.1\r\nHost: {at}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )
        .into_bytes();
        let payload = vec![0u8; 1 << 20];
        burst.push(0x82);
        burst.push(0x80 | 127);
        burst.extend_from_slice(&u64::try_from(payload.len()).unwrap().to_be_bytes());
        burst.extend_from_slice(&[0, 0, 0, 0]);
        burst.extend_from_slice(&payload);
        let _ = stream.write_all(&burst);
        std::thread::sleep(Duration::from_secs(2));
    });
    let Accepted::Connection(mut conn) = listener.accept().unwrap() else {
        panic!("admitted");
    };
    conn.reader
        .set_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = Vec::new();
    let e = conn
        .reader
        .read_frame(&mut buf, 64 << 10)
        .expect_err("a 1 MiB first message is refused");
    assert!(
        e.to_string().contains("broke the wire format"),
        "refused by the channel's bound: {e}"
    );
    sending.join().unwrap();
}

/// One WebSocket message as a client sends it: binary, masked with a key of
/// zeros, which leaves the payload as it is.
fn masked(payload: &[u8]) -> Vec<u8> {
    let mut out = vec![0x82];
    match payload.len() {
        n if n < 126 => out.push(0x80 | u8::try_from(n).unwrap()),
        n if n <= 0xffff => {
            out.push(0x80 | 126);
            out.extend_from_slice(&u16::try_from(n).unwrap().to_be_bytes());
        }
        n => {
            out.push(0x80 | 127);
            out.extend_from_slice(&u64::try_from(n).unwrap().to_be_bytes());
        }
    }
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(payload);
    out
}

/// The payload of the next message a server sends.
fn unmasked(stream: &mut std::net::TcpStream) -> Vec<u8> {
    use std::io::Read;
    let mut head = [0u8; 2];
    stream.read_exact(&mut head).unwrap();
    let len = match head[1] & 0x7f {
        126 => {
            let mut n = [0u8; 2];
            stream.read_exact(&mut n).unwrap();
            usize::from(u16::from_be_bytes(n))
        }
        127 => {
            let mut n = [0u8; 8];
            stream.read_exact(&mut n).unwrap();
            usize::try_from(u64::from_be_bytes(n)).unwrap()
        }
        n => usize::from(n),
    };
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).unwrap();
    payload
}

/// A frame's body as the link encodes it, without its length.
fn body(frame: &guatiao_source_remote::protocol::Frame<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    frame.encode(&mut out, usize::MAX).unwrap();
    out.split_off(4)
}

/// A server's reader that holds the PROOF until told to hand it over, so the
/// link has not checked it while a client measures what the server takes.
/// With `raise`, the channel reads that many messages ahead from the PROOF
/// on, as it would if the link admitted the peer before checking it.
struct HeldAtProof {
    inner: Box<dyn guatiao_source_remote::transport::FrameRead>,
    reads: usize,
    raise: Option<usize>,
    go: std::sync::mpsc::Receiver<()>,
}

impl guatiao_source_remote::transport::FrameRead for HeldAtProof {
    fn read_frame(&mut self, buf: &mut Vec<u8>, max: usize) -> std::io::Result<bool> {
        let read = self.inner.read_frame(buf, max);
        self.reads += 1;
        if self.reads == 2 {
            if let Some(frames) = self.raise {
                self.inner.set_read_ahead(frames).unwrap();
            }
            let _ = self.go.recv_timeout(Duration::from_secs(30));
        }
        read
    }

    fn set_timeout(&mut self, timeout: Option<Duration>) -> std::io::Result<()> {
        self.inner.set_timeout(timeout)
    }

    fn set_max_frame(&mut self, bytes: usize) {
        self.inner.set_max_frame(bytes);
    }

    fn set_max_frame_after(&mut self, messages: usize, bytes: usize) -> bool {
        self.inner.set_max_frame_after(messages, bytes)
    }

    fn set_read_ahead(&mut self, frames: usize) -> std::io::Result<()> {
        self.inner.set_read_ahead(frames)
    }

    fn peer_id(&self) -> Option<String> {
        self.inner.peer_id()
    }
}

/// A message of the junk-PROOF tests.
const MESSAGE: usize = 1 << 20;

/// How many bytes a stranger's socket takes behind a junk PROOF the server
/// holds unchecked: the client sends HELLO, then the PROOF, then up to 96
/// messages of 1 MiB until a write finds no room for a second, and only
/// then lets the server check the PROOF and refuse it. The server's channel
/// reads `raise` messages ahead from the PROOF on, or what it starts at.
fn taken_behind_a_junk_proof(raise: Option<usize>) -> usize {
    use guatiao_source_remote::protocol::Frame;
    use std::io::{Read, Write};
    const SENT: usize = 96;
    const FULL: Duration = Duration::from_secs(1);
    let server = common::server(LinkOptions::new(Trust::Trusted).key(KEY));
    let listener = WsListen::bind("127.0.0.1:0", common::permit(&["127.0.0.1"])).unwrap();
    let at = listener.local_addr().unwrap();
    let (told, heard) = std::sync::mpsc::channel();
    let (go, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if let Ok(Accepted::Connection(mut conn)) = listener.accept() {
            conn.reader = Box::new(HeldAtProof {
                inner: conn.reader,
                reads: 0,
                raise,
                go: wait,
            });
            let _ = told.send(server.serve(conn).map(|_| ()).map_err(|e| format!("{e:?}")));
        }
    });

    let mut stream = std::net::TcpStream::connect(at).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream
        .write_all(
            format!(
                "GET /remote HTTP/1.1\r\nHost: {at}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
            )
            .as_bytes(),
        )
        .unwrap();
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        head.push(byte[0]);
    }
    assert!(
        head.starts_with(b"HTTP/1.1 101"),
        "{}",
        String::from_utf8_lossy(&head)
    );
    let hello = Frame::Hello {
        trust: Trust::Trusted,
        nonce: [7; 16],
        options: common::hello_options(),
    };
    stream.write_all(&masked(&body(&hello))).unwrap();
    let welcome = unmasked(&mut stream);
    assert!(
        matches!(
            Frame::decode(&welcome, guatiao::Alloc::rust()),
            Ok(Frame::Welcome { .. })
        ),
        "the server answers with a WELCOME"
    );
    stream
        .write_all(&masked(&body(&Frame::Proof { proof: &[0; 32] })))
        .unwrap();

    // While the server holds the PROOF, how much of what follows the socket
    // takes before it stops taking any. A write that waited out its timeout
    // found no room: Linux answers with the few bytes it could copy in that
    // time rather than an error. The PROOF is checked only after, so what
    // the refused channel drains as it closes is not counted.
    stream.set_write_timeout(Some(FULL)).unwrap();
    let message = masked(&vec![0u8; MESSAGE]);
    let mut taken = 0;
    'sending: for _ in 0..SENT {
        let mut at = 0;
        while at < message.len() {
            let end = message.len().min(at + (64 << 10));
            let started = std::time::Instant::now();
            match stream.write(&message[at..end]) {
                Ok(0) | Err(_) => break 'sending,
                Ok(n) => {
                    at += n;
                    taken += n;
                }
            }
            if started.elapsed() >= FULL {
                break 'sending;
            }
        }
    }
    go.send(()).unwrap();
    let why = heard
        .recv_timeout(Duration::from_secs(20))
        .unwrap()
        .expect_err("the server refuses the junk PROOF");
    assert!(why.contains("does not hold this link's key"), "{why}");
    taken
}

/// A stranger past the address rules answers the WELCOME with a junk PROOF
/// and then 1 MiB messages while the server has not checked the PROOF: the
/// channel reads one of those messages ahead and no more, so the stranger's
/// socket stops taking bytes once that one and the transport's buffers are
/// full. A channel reading 64 ahead takes at least 48 more; the kernel's
/// buffers, as large as its autotuning makes them, are in both counts.
#[test]
fn a_stranger_behind_a_junk_proof_has_one_message_read_ahead() {
    let held = taken_behind_a_junk_proof(None);
    let raised = taken_behind_a_junk_proof(Some(64));
    eprintln!("behind a junk PROOF the socket took {held} bytes, {raised} with 64 read ahead");
    assert!(
        raised >= held + 48 * MESSAGE,
        "the server took {held} bytes behind a PROOF it had not checked, {raised} reading 64 messages \
         of {MESSAGE} ahead: it reads more than one ahead"
    );
}

/// What a program's HTTP server does with a WebSocket request on `stream`:
/// reads it, answers `101`, and takes the connection over as a channel.
fn take_over<S: std::io::Read + std::io::Write>(
    mut stream: S,
    taken: impl FnOnce(S) -> Taken,
    limits: Limits,
) -> Channel {
    // A byte at a time, so nothing past the request is read.
    let mut request = Vec::new();
    let mut byte = [0u8; 1];
    while !request.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        request.push(byte[0]);
    }
    let request = String::from_utf8(request).unwrap();
    let header = |name: &'static str| {
        request
            .lines()
            .filter_map(|line| line.split_once(':'))
            .filter(move |(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.trim())
    };
    let key = header("sec-websocket-key").next().expect("a key");
    let answer = Answer::to(key.as_bytes(), header("sec-websocket-protocol"));
    let mut response = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {}\r\n",
        answer.accept()
    );
    if let Some(protocol) = answer.protocol() {
        response += &format!("Sec-WebSocket-Protocol: {protocol}\r\n");
    }
    response += "\r\n";
    stream.write_all(response.as_bytes()).unwrap();
    stream.flush().unwrap();
    answer
        .channel(taken(stream), limits, Frames::Binary)
        .unwrap()
}

fn plain(tcp: TcpStream) -> Taken {
    Taken {
        tcp,
        tls: None,
        read: Vec::new(),
    }
}

/// A server behind a listener of its own, standing for an HTTP server's
/// port; answers the port.
fn serve_taken(server: Server) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        while let Ok((tcp, from)) = listener.accept() {
            let server = server.clone();
            std::thread::spawn(move || {
                let channel = take_over(tcp, plain, ws::limits());
                let conn = ws::from_channel(channel, &format!("page at {from}"), false);
                let _ = server.serve(conn);
            });
        }
    });
    port
}

#[test]
fn a_socket_taken_over_from_an_http_server_carries_a_link() {
    let server = common::server(LinkOptions::new(Trust::Trusted).key(KEY));
    let port = serve_taken(server.clone());
    let source = over_ws(port, LinkOptions::new(Trust::Trusted).key(KEY));
    let (registry, refused) = refresh(source);
    assert!(refused.is_empty(), "{refused:?}");
    let greeter = registry
        .offers::<dyn Greeter>()
        .next()
        .unwrap()
        .shared()
        .unwrap();
    assert_eq!(greeter.shout("page"), "HELLO, PAGE");
    // A call back over the same socket.
    let ear = Ear::new();
    greeter.greet_into("page", &mut ear.twin()).unwrap();
    assert_eq!(*ear.heard.lock().unwrap(), ["hello, page", "twice"]);
    assert_eq!(server.links(), 1);
}

#[test]
fn a_wrong_key_over_a_socket_taken_over_is_refused() {
    let server = common::server(LinkOptions::new(Trust::Trusted).key(KEY));
    let port = serve_taken(server.clone());
    let (registry, refused) = refresh(over_ws(
        port,
        LinkOptions::new(Trust::Trusted).key(b"other"),
    ));
    assert_eq!(registry.offers::<dyn Greeter>().count(), 0);
    assert!(
        refused
            .iter()
            .any(|r| r.contains("does not hold this link's key")),
        "{refused:?}"
    );
    assert_eq!(server.links(), 0);
}

/// A channel made with limits of its own is held to the handshake's bound
/// from `from_channel` on: a message past it is refused, though the reader
/// that asks for it allows more.
#[test]
fn a_channel_made_with_other_limits_is_held_to_the_handshake_bound() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    client
        .write_all(
            b"GET / HTTP/1.1\r\nHost: h\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
              Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
        )
        .unwrap();
    let (tcp, _) = listener.accept().unwrap();
    let channel = take_over(tcp, plain, Limits::default());
    let mut conn = ws::from_channel(channel, "a page", false);
    // A masked binary message of 256 KiB, under the channel's own 1 MiB.
    let mut message = vec![0x82, 0xff];
    message.extend_from_slice(&(256u64 << 10).to_be_bytes());
    message.extend_from_slice(&[0; 4]);
    message.resize(message.len() + (256 << 10), 0);
    let sending = std::thread::spawn(move || {
        // The server may close before all of it went.
        let _ = client.write_all(&message);
        client
    });
    // The channel reads ahead of its reader, so the message is judged first.
    std::thread::sleep(Duration::from_millis(500));
    let mut frame = Vec::new();
    let read = conn.reader.read_frame(&mut frame, 1 << 20);
    assert_eq!(
        read.map_err(|e| e.kind()),
        Err(std::io::ErrorKind::InvalidData)
    );
    drop(conn);
    drop(sending.join().unwrap());
}

/// TLS the program ran itself before taking the socket over: the link runs
/// at server TLS, the client's key proof over it.
#[cfg(feature = "tls")]
#[test]
fn a_tls_socket_taken_over_carries_a_link_at_server_tls() {
    let identity = Identity::generate().unwrap();
    let config = rustls::ServerConfig::builder_with_provider(coqui_peer_tls::crypto_provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(identity.certificate_chain(), identity.private_key_der())
        .unwrap();
    let config = Arc::new(config);
    let server = common::server(LinkOptions::new(Trust::ServerTls).key(KEY));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        while let Ok((mut tcp, _)) = listener.accept() {
            let mut session = rustls::ServerConnection::new(config.clone()).unwrap();
            while session.is_handshaking() {
                session.complete_io(&mut tcp).unwrap();
            }
            let server = server.clone();
            std::thread::spawn(move || {
                let channel = take_over(
                    rustls::StreamOwned::new(session, tcp),
                    |stream| Taken {
                        tcp: stream.sock,
                        tls: Some(stream.conn),
                        read: Vec::new(),
                    },
                    ws::limits(),
                );
                let _ = server.serve(ws::from_channel(channel, "a page", true));
            });
        }
    });
    let client = TlsConfig::new(Identity::generate().unwrap())
        .server_tls()
        .pins([identity.fingerprint()]);
    let source = RemoteSource::new(
        Box::new(
            WsConnect::new(&format!("wss://127.0.0.1:{port}/remote"))
                .tls(&client)
                .unwrap(),
        ),
        LinkOptions::new(Trust::ServerTls).key(KEY),
    );
    let (registry, refused) = refresh(source);
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(registry.offers::<dyn Greeter>().count(), 1);
}
