# guatiao-source-remote

[![Crate](https://img.shields.io/crates/v/guatiao-source-remote.svg)](https://crates.io/crates/guatiao-source-remote)
[![docs.rs](https://img.shields.io/docsrs/guatiao-source-remote)](https://docs.rs/guatiao-source-remote)
[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guatiao/blob/main/LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/Boriken-Dev/guatiao/test.yaml)](https://github.com/Boriken-Dev/guatiao/actions/workflows/test.yaml)

[guatiao](https://crates.io/crates/guatiao) providers called across a
process, a machine or a network. A device runs a **server** over its own
registry; a host adds a **remote source** and, after `refresh()`, calls
the device's providers through the same kind traits and C tables as a
library it loaded itself, in any language.

> **Status: alpha.** Released in lockstep with `guatiao`.

## Features

- **Every slot shape** — borrowed, taken and lent arguments, every
  answer, objects both ways, refusals with their status and words.
- **Calls both ways** — a listener lent to a remote provider is called
  back over the same link during the call, on the thread that lent it.
- **Lifetimes across the link** — a remote object holds its library on
  the far side until its handle is dropped, its call is cancelled or the
  link is lost; a dead peer answers `GONE`, and `refresh()` connects again.
- **Few bytes, few round trips** — ids interned at the handshake,
  arguments typed by the kind's description, calls pipelined and answered
  in any order: `greet("world")` is a 15-byte frame.
- **One protocol, stated for every language** — frames, the handshake and
  the security choices in `docs/remote.md`, shared vectors, and a C client
  and server in the tests.
- **One security choice per link, the same on every transport** —
  `none` (peers admitted by an access control list, a pre-shared key
  proved both ways), `server-tls` (the server proven by its certificate,
  the client by the key or a token inside TLS: what a browser page can
  do) or `mutual-tls` (each side known by its certificate's fingerprint,
  unknown clients waiting until an operator accepts them): none on the
  same machine and mutual TLS across a network unless named. A client
  pins its server, or trusts it by the web PKI (`roots`: a CA bundle or
  the operating system's authorities), or both.
- **Transports** — a server in a child process (isolation); the same
  machine through a Unix socket or a named pipe, or through shared memory
  (a few microseconds a call); TCP, QUIC (with datagrams beside the
  calls), WebSocket (`ws://`, `wss://`, what a page opens) and
  WebTransport (`https://`, what a page opens with the server's
  certificate pinned by its hash) at any security; RDMA (experimental,
  Linux) with none.

## Installation

```toml
[dependencies]
guatiao-source-remote = { version = "=0.0.0-alpha.1", features = ["tcp"] }
```

| Flag | Adds | Needed for |
| --- | --- | --- |
| `tcp` | `coqui-peer-psk`, `sha2`, `getrandom`, `coqui-net-acl`, `windows-sys` (Windows only) | TCP with no TLS |
| `tls` | `tcp`, `coqui-peer`, `coqui-peer-tls`, `rustls` (ring) | TLS 1.3, and 1.2 where a policy allows it: server TLS and mutual TLS (over TCP, `wss://` with `ws`, and WebTransport) |
| `platform-roots` | `tls`, `rustls-platform-verifier` | a server verified by the operating system's certificate authorities (`roots = "platform"`) |
| `quic` | `tls`, `quinn`, `tokio` | QUIC, with datagrams |
| `local` | `interprocess`, `windows-sys` (Windows only) | a Unix socket or a named pipe |
| `shm` | `local`, `memmap2` | shared memory beside a local connection |
| `ws` | `tcp`, `coqui-transport-web`, `coqui-peer`, `url` | WebSocket: what a browser page connects to; `ws://` on this machine alone unless named, `wss://` with `tls` |
| `webtransport` | `tls`, `coqui-transport-web`, `url` | WebTransport: HTTP/3 over QUIC, a page's link with the server's certificate pinned by its hash; mutual TLS, server TLS or no security |

`ws` and `webtransport` take their channels from
[coqui-transport-web](https://github.com/Boriken-Dev/coqui-transport-web), a git dependency
until it is released, which keeps this crate from being published to
crates.io before then.

Until the coqui crates are released, `tls` (and so `ws`' `wss://` and
`webtransport`) builds against coqui-peer-tls, coqui-peer and coqui-net-acl
by git revision, and `tcp` against coqui-peer-psk, which is itself a git
dependency. A project depending on this crate with `tls` adds the patch the
workspace manifest holds:

```toml
[patch.crates-io]
coqui-peer-tls = { git = "https://github.com/Boriken-Dev/coqui-peer-tls", rev = "427daf8d130e2a55fc9288c7953bab79ab0b13cc" }
coqui-peer = { git = "https://github.com/Boriken-Dev/coqui-peer", rev = "0af42bb803bf8f8f3e1c3fa96be05e44f8436429" }
coqui-net-acl = { git = "https://github.com/Boriken-Dev/coqui-net-acl", rev = "c8e7f7c1c566ba050df36277711c369c40f64514" }
```

Kind tables are built at run time through `guatiao-libffi` (libffi, built
from C).

## Usage

A host:

```rust,ignore
use guatiao_source_remote::transport::tcp::TcpConnect;
use guatiao_source_remote::{LinkOptions, RemoteSource, Trust};

let source = RemoteSource::new(
    Box::new(TcpConnect::new("192.0.2.21:7000")),
    LinkOptions::new(Trust::Trusted).key(&key),
);
registry.add_source("device", source)?;
registry.refresh();
let greeter = registry.offers::<dyn Greeter>().next().unwrap().shared().unwrap();
greeter.greet("ana")?;
```

A host in any other language adds the library file (built with the `entry`
feature) with a configuration
map (`{"connect": "tcp://192.0.2.21:7000", "security": "none", "key_file":
"link.key"}`, or `{"child": [...]}` for a server in a child process), or
names directories of peer manifests (`{"dirs": ["peers"]}`): each
`<name>.guatiao` of `type = "remote"` is a peer, its libraries
served as `<name>/<id>`. The keys are the schema the library file declares
(`include/remote.settings.json`, `RemoteSettings` in Rust): a key outside it is
refused before the file is mapped, and each setting states its type, default
and what it does.

A server:

```text
guatiao-remote-server --listen tcp://192.0.2.21:7000 --security none \
    --range 192.0.2.0/24 --key-file link.key \
    --kinds greeter_kind.kinds.json --scan /opt/providers
guatiao-remote-server --listen tcp://0.0.0.0:7000 \
    --state-dir /var/lib/guatiao-remote --kinds greeter_kind.kinds.json --scan /opt/providers
```

A host reaches the second, at mutual TLS (a network's default), with
`{"connect": "tcp://192.0.2.21:7000", "state_dir": "state", "pins":
["sha256:..."]}`; the server lists it as waiting (`--state-dir DIR
--waiting`) until accepted (`--accept sha256:...`).

## License

[MPL-2.0](https://github.com/Boriken-Dev/guatiao/blob/main/LICENSE).
