// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `guatiao-remote-server`: a registry's providers, served to hosts.

#![forbid(unsafe_code)]

extern crate alloc;

use core::time::Duration;
use std::path::PathBuf;
use std::process::ExitCode;

use guatiao::library::{ImportSearch, Registry};
use guatiao::{Alloc, Map, Value};
use guatiao_source_remote::config::{Security, options_of, security_of};
use guatiao_source_remote::{Kinds, LinkOptions, Server, Trust};

#[cfg(any(feature = "tcp", feature = "local"))]
use front::Front;

/// Connections in their handshake at once, unless `--max-handshakes` says.
const MAX_HANDSHAKES: usize = 64;

/// Connections from one address in their handshake at once, unless
/// `--max-handshakes-of-an-address` says.
const MAX_HANDSHAKES_OF_AN_ADDRESS: usize = 32;

const USAGE: &str = "\
guatiao-remote-server (--stdio | --listen URL) [options]
guatiao-remote-server --state-dir DIR (--waiting | --accept FINGERPRINT)

  --stdio               serve one link on stdin and stdout (a host's child)
  --listen URL          serve every link to URL: tcp://ADDRESS:PORT (TCP;
                        tls://ADDRESS:PORT the same, TLS required),
                        quic://ADDRESS:PORT (QUIC, UDP), ws://ADDRESS:PORT and
                        wss://ADDRESS:PORT (WebSocket, a browser's, without
                        and with TLS), https://ADDRESS:PORT (WebTransport,
                        HTTP/3 over QUIC, a browser's), local://name (a
                        socket path or a pipe name), shm://name,
                        rdma://ADDRESS:PORT (RDMA, experimental, Linux only)
  --security MODE       none | server-tls | mutual-tls: none on --stdio,
                        local:// and shm:// (the only one they run), mutual-tls
                        on the network transports unless told; ws:// and
                        rdma:// run none alone, wss:// and tls:// TLS alone,
                        quic:// and https:// any; server-tls proves clients
                        by --key-file or --token-file
  --range CIDR          admit peers from this address range (repeatable): a
                        permit rule of the access control list, which denies
                        what no rule permits
  --acl PATH            the access control list, a TOML, JSON, YAML or CFG file
                        ([[rule]] action, source, destination, port,
                        fingerprint; default); none needs it or --range
  --key-file PATH       the pre-shared key clients prove (none, server-tls)
  --token-file PATH     the token every client presents (server-tls,
                        mutual-tls): the file's text, a last line end left out
  --state-dir DIR       TLS: this server's identity (DIR/identity.pem, made
                        when absent) and its trust store (DIR/peers): unless
                        --pin is given, clients it does not know wait there
                        until accepted
  --identity PATH       TLS: the identity file instead (made when absent);
                        https:// presents certificates it makes itself, a
                        new one every six days, which a page pins by hash,
                        unless this or --state-dir names one
  --plain-beyond-loopback
                        ws://: listen on any address, not on this machine alone,
                        with nothing encrypted (said at start)
  --hashes-file PATH    https://: write the hashes a page pins (a JSON list
                        of sha256:<hex>, the certificate presented and the
                        next) here, again at every new certificate
  --pin FINGERPRINT     TLS: trust this client (repeatable); with any, the
                        trust store no longer decides
  --policy PATH         TLS: the TLS policy, a TOML, JSON, YAML or CFG file
                        (default modern, TLS 1.3 only); its [acl] is the access
                        control list
  --waiting             list the clients waiting in --state-dir, then exit
  --accept FINGERPRINT  accept a waiting client in --state-dir, then exit
  --rdma-device NAME    the RDMA device rdma:// goes through (default: the first)
  --kinds PATH          a kind description document (repeatable): the
                        descriptions served for the kinds it names, needed
                        for providers that describe none themselves
  --load PATH           a library to load (repeatable)
  --scan DIR            a directory of libraries to load (repeatable)
  --source PATH[=JSON]  a source file and its configuration (repeatable)
  --import-search WORD  library | path: where Windows finds what a loaded
                        file imports; path adds the current directory and
                        PATH, as the Python bridge's python3.dll needs
                        (default library: beside the file, beside this
                        program, the system directory)
  --refresh-ms N        refresh the sources every N milliseconds
  --max-calls N         calls one link may have running at once
  --max-frame N         the largest frame read, in bytes
  --max-handshakes N    connections in their handshake at once (default 64);
                        when full, a waiting connection gives way to the
                        newcomer
  --max-handshakes-of-an-address N
                        connections from one address (an IPv6 /64) in their
                        handshake at once (default 32, at most
                        --max-handshakes)";

struct Args {
    stdio: bool,
    listen: Option<String>,
    security: Option<Security>,
    ranges: Vec<String>,
    acl: Option<PathBuf>,
    key_file: Option<PathBuf>,
    token_file: Option<PathBuf>,
    state_dir: Option<PathBuf>,
    identity: Option<PathBuf>,
    hashes_file: Option<PathBuf>,
    plain_beyond_loopback: bool,
    pins: Vec<String>,
    policy: Option<PathBuf>,
    waiting: bool,
    accept: Option<String>,
    rdma_device: Option<String>,
    kinds: Vec<PathBuf>,
    load: Vec<PathBuf>,
    scan: Vec<PathBuf>,
    sources: Vec<(PathBuf, Option<String>)>,
    import_search: ImportSearch,
    refresh: Option<Duration>,
    max_calls: Option<usize>,
    max_frame: Option<usize>,
    max_handshakes: usize,
    max_handshakes_of_an_address: usize,
}

fn parse() -> Result<Args, String> {
    parse_from(std::env::args().skip(1))
}

fn parse_from(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut it = args.into_iter();
    let mut max_handshakes_of_an_address: Option<usize> = None;
    let mut a = Args {
        stdio: false,
        listen: None,
        security: None,
        ranges: Vec::new(),
        acl: None,
        key_file: None,
        token_file: None,
        state_dir: None,
        identity: None,
        hashes_file: None,
        plain_beyond_loopback: false,
        pins: Vec::new(),
        policy: None,
        waiting: false,
        accept: None,
        rdma_device: None,
        kinds: Vec::new(),
        load: Vec::new(),
        scan: Vec::new(),
        sources: Vec::new(),
        import_search: ImportSearch::Library,
        refresh: None,
        max_calls: None,
        max_frame: None,
        max_handshakes: MAX_HANDSHAKES,
        max_handshakes_of_an_address: MAX_HANDSHAKES_OF_AN_ADDRESS,
    };
    let need = |it: &mut dyn Iterator<Item = String>, flag: &str| {
        it.next()
            .ok_or_else(|| format!("{flag} needs a value\n\n{USAGE}"))
    };
    let num = |v: String, flag: &str| {
        v.parse::<u64>()
            .map_err(|_| format!("{flag} takes a whole number, not `{v}`"))
    };
    let positive = |v: String, flag: &str| match num(v, flag)? {
        0 => Err(format!("{flag} must be at least 1")),
        n => usize::try_from(n).map_err(|_| format!("{flag} is too large: {n}")),
    };
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--stdio" => a.stdio = true,
            "--listen" => a.listen = Some(need(&mut it, &flag)?),
            "--security" => {
                a.security =
                    Some(security_of(&need(&mut it, &flag)?).map_err(|e| e.message().to_string())?);
            }
            "--range" => a.ranges.push(need(&mut it, &flag)?),
            "--acl" => a.acl = Some(need(&mut it, &flag)?.into()),
            "--key-file" => a.key_file = Some(need(&mut it, &flag)?.into()),
            "--token-file" => a.token_file = Some(need(&mut it, &flag)?.into()),
            "--state-dir" => a.state_dir = Some(need(&mut it, &flag)?.into()),
            "--identity" => a.identity = Some(need(&mut it, &flag)?.into()),
            "--hashes-file" => a.hashes_file = Some(need(&mut it, &flag)?.into()),
            "--plain-beyond-loopback" => a.plain_beyond_loopback = true,
            "--pin" => a.pins.push(need(&mut it, &flag)?),
            "--policy" => a.policy = Some(need(&mut it, &flag)?.into()),
            "--waiting" => a.waiting = true,
            "--accept" => a.accept = Some(need(&mut it, &flag)?),
            "--rdma-device" => a.rdma_device = Some(need(&mut it, &flag)?),
            "--kinds" => a.kinds.push(need(&mut it, &flag)?.into()),
            "--load" => a.load.push(need(&mut it, &flag)?.into()),
            "--scan" => a.scan.push(need(&mut it, &flag)?.into()),
            "--source" => {
                let v = need(&mut it, &flag)?;
                a.sources.push(match v.split_once('=') {
                    Some((p, json)) => (p.into(), Some(json.to_string())),
                    None => (v.into(), None),
                });
            }
            "--import-search" => {
                a.import_search = match need(&mut it, &flag)?.as_str() {
                    "library" => ImportSearch::Library,
                    "path" => ImportSearch::Path,
                    other => return Err(format!("{flag} is library or path, not `{other}`")),
                };
            }
            "--refresh-ms" => {
                a.refresh = Some(Duration::from_millis(num(need(&mut it, &flag)?, &flag)?));
            }
            "--max-calls" => a.max_calls = Some(num(need(&mut it, &flag)?, &flag)? as usize),
            "--max-frame" => a.max_frame = Some(num(need(&mut it, &flag)?, &flag)? as usize),
            "--max-handshakes" => {
                a.max_handshakes = positive(need(&mut it, &flag)?, &flag)?;
            }
            "--max-handshakes-of-an-address" => {
                max_handshakes_of_an_address = Some(positive(need(&mut it, &flag)?, &flag)?);
            }
            "-h" | "--help" => return Err(USAGE.to_string()),
            other => return Err(format!("`{other}` is not an option\n\n{USAGE}")),
        }
    }
    a.max_handshakes_of_an_address = match max_handshakes_of_an_address {
        Some(n) if n > a.max_handshakes => {
            return Err(format!(
                "--max-handshakes-of-an-address ({n}) cannot exceed --max-handshakes ({})",
                a.max_handshakes
            ));
        }
        Some(n) => n,
        None => MAX_HANDSHAKES_OF_AN_ADDRESS.min(a.max_handshakes),
    };
    if a.waiting || a.accept.is_some() {
        if a.state_dir.is_none() {
            return Err(format!(
                "--waiting and --accept need --state-dir\n\n{USAGE}"
            ));
        }
        return Ok(a);
    }
    if a.stdio == a.listen.is_some() {
        return Err(format!("name one of --stdio and --listen\n\n{USAGE}"));
    }
    Ok(a)
}

/// Configuration files, read through anycfg into a value: `.toml`, `.json`,
/// `.yaml` and `.yml` by extension, and `.cfg` by a `#!toml|json|yaml` first
/// line (removed), else TOML. Any other extension is refused.
#[cfg(feature = "tcp")]
mod documents {
    use std::sync::OnceLock;

    use anycfg::{Formats, Options};
    use guatiao::Value;
    use guatiao_serde::Presentation;

    fn build() -> Result<Formats<Value>, anycfg::Error> {
        let mut formats = Formats::new();
        guatiao_serde::anycfg::register(&mut formats, Presentation::new())?;
        formats.register_auto(["cfg"], "toml")?;
        Ok(formats)
    }

    /// The file at `path` as a value; the error names the file.
    pub(super) fn read(path: &std::path::Path) -> Result<Value, String> {
        static FORMATS: OnceLock<Formats<Value>> = OnceLock::new();
        FORMATS
            .get_or_init(|| build().expect("the formats register"))
            .load(path, Options::new())
            .map_err(|e| e.to_string())
    }
}

#[cfg(feature = "tcp")]
fn document(path: &std::path::Path) -> Result<Value, String> {
    documents::read(path)
}

#[cfg(all(test, feature = "tcp"))]
mod document_tests {
    use super::document;

    fn write(dir: &std::path::Path, name: &str, text: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn a_document_is_read_by_extension_or_by_its_first_line() {
        let dir = std::env::temp_dir().join(format!("guatiao-server-doc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let files = [
            write(&dir, "a.toml", "port = 7\nname = \"x\"\n"),
            write(&dir, "b.json", "{\"port\": 7, \"name\": \"x\"}"),
            write(&dir, "c.yaml", "port: 7\nname: x\n"),
            write(&dir, "d.yml", "port: 7\nname: x\n"),
            write(&dir, "e.cfg", "port = 7\nname = \"x\"\n"),
            write(&dir, "f.cfg", "#!json\n{\"port\": 7, \"name\": \"x\"}"),
            write(&dir, "g.cfg", "#!yaml\nport: 7\nname: x\n"),
        ];
        for path in &files {
            let value = document(path).unwrap_or_else(|e| panic!("{e}"));
            let map: &guatiao::Map = guatiao::value::convert::TryAsRef::try_as_ref(&value)
                .unwrap_or_else(|| panic!("{} is not a map", path.display()));
            assert_eq!(
                map.get("name")
                    .and_then(guatiao::value::convert::TryAsRef::<str>::try_as_ref),
                Some("x"),
                "{}",
                path.display()
            );
        }
        let other = write(&dir, "h.conf", "port = 7\n");
        let why = document(&other).unwrap_err();
        assert_eq!(why.matches("h.conf").count(), 1, "{why}");
        let broken = write(&dir, "i.json", "{\"secret-value\" 7}");
        let why = document(&broken).unwrap_err();
        assert_eq!(why.matches("i.json").count(), 1, "the file once: {why}");
        assert!(!why.contains("secret-value"), "{why}");
        assert_eq!(why.matches("line 1").count(), 1, "the position once: {why}");
        // After a format line the position counts it, once.
        let after = write(&dir, "j.cfg", "#!json\n{\n\"secret-value\" 7}");
        let why = document(&after).unwrap_err();
        assert!(why.contains("line 3"), "{why}");
        assert!(!why.contains("line 2"), "{why}");
        assert!(!why.contains("secret-value"), "{why}");
        let missing = dir.join("absent.toml");
        let why = document(&missing).unwrap_err();
        assert_eq!(why.matches("absent.toml").count(), 1, "{why}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn config_map(json: Option<&str>) -> Result<Map, String> {
    let Some(json) = json else {
        return Ok(Map::new());
    };
    let v: Value = guatiao_serde::text::json::from_str(
        json,
        Alloc::rust(),
        guatiao_serde::Presentation::new(),
    )
    .map_err(|e| format!("a source's configuration is not JSON: {e}"))?;
    Map::try_from(v).map_err(|_| "a source's configuration is not a JSON object".to_string())
}

fn registry(a: &Args) -> Result<(Registry, Kinds), String> {
    let mut kinds = Kinds::new();
    for path in &a.kinds {
        // The refusal names the file.
        kinds.load(path, None).map_err(|e| e.to_string())?;
    }
    let mut registry = Registry::new("guatiao-remote-server", env!("CARGO_PKG_VERSION"));
    registry.set_import_search(a.import_search);
    for path in &a.load {
        registry
            .load_file(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    for dir in &a.scan {
        guatiao::library::scan_dir(&mut registry, dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    for (path, json) in &a.sources {
        registry
            .add_source_file(path, &config_map(json.as_deref())?)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok((registry, kinds))
}

/// `path` as a configuration's text.
fn path_text(path: &std::path::Path) -> String {
    path.display().to_string()
}

/// The link options the flags name, read as a source's configuration
/// reads its `key_file`, `token_file`, `max_calls` and `max_frame`.
fn options(a: &Args, trust: Trust) -> Result<LinkOptions, String> {
    let mut map = Map::new();
    if let Some(path) = &a.key_file {
        map.set("key_file", path_text(path).as_str());
    }
    if let Some(path) = &a.token_file {
        map.set("token_file", path_text(path).as_str());
    }
    if let Some(n) = a.max_calls {
        map.set("max_calls", n as u64);
    }
    if let Some(n) = a.max_frame {
        map.set("max_frame", n as u64);
    }
    options_of(&map, trust).map_err(|e| e.message().to_string())
}

/// The pairing commands: list the waiting clients, or accept one.
fn pairing(a: &Args) -> Result<(), String> {
    #[cfg(feature = "tls")]
    {
        use guatiao_source_remote::transport::tls::{
            IDENTITY_FILE, PeerId, TrustStore, storage::Folder,
        };
        let dir = a.state_dir.as_deref().unwrap_or(std::path::Path::new("."));
        let peers = dir.join("peers");
        // `peers` is made for the first client: until then the identity says a
        // server keeps its state here.
        if !peers.is_dir() && !dir.join(IDENTITY_FILE).is_file() {
            return Err(format!("{}: no trust store there", dir.display()));
        }
        let store = TrustStore::open(Folder::at(peers));
        if a.waiting {
            for entry in store.waiting().map_err(|e| e.to_string())? {
                match entry.source {
                    Some(source) => println!("{} from {source}", entry.id),
                    None => println!("{}", entry.id),
                }
            }
        }
        if let Some(text) = &a.accept {
            let id: PeerId = text
                .parse()
                .map_err(|_| format!("`{text}` is not a fingerprint"))?;
            store.accept(&id).map_err(|e| format!("{id}: {e}"))?;
            println!("accepted {id}");
        }
        Ok(())
    }
    #[cfg(not(feature = "tls"))]
    {
        let _ = a;
        Err("--waiting and --accept are the secure level's, which this build lacks".to_string())
    }
}

/// Prints what a refresh refused and what its sources told: a note is told
/// by one refresh only, the first, the periodic ones included.
fn say_refreshed(refreshed: &guatiao::library::Refreshed) {
    for r in &refreshed.refused {
        eprintln!("guatiao-remote-server: {}: {}", r.source, r.reason);
    }
    for (source, note) in &refreshed.notes {
        match note.subject() {
            "" => eprintln!("guatiao-remote-server: {source}: {}", note.text()),
            about => eprintln!("guatiao-remote-server: {source}: {about}: {}", note.text()),
        }
    }
}

fn run() -> Result<(), String> {
    let a = parse()?;
    if a.waiting || a.accept.is_some() {
        return pairing(&a);
    }
    let (registry, kinds) = registry(&a)?;
    let scheme = match a.listen.as_deref() {
        Some(url) => url
            .split_once("://")
            .ok_or_else(|| format!("--listen takes scheme://address, not `{url}`"))?
            .0
            .to_string(),
        None => "stdio".to_string(),
    };
    let security = a.security.unwrap_or_else(|| Security::default_for(&scheme));
    let local = matches!(scheme.as_str(), "stdio" | "local" | "shm");
    if local && security != Security::None {
        return Err(format!(
            "{scheme} runs on this machine with no TLS, and --security is {}: leave it out",
            security.name()
        ));
    }
    if a.plain_beyond_loopback && scheme != "ws" {
        return Err(format!(
            "--plain-beyond-loopback is for ws://, which listens on this machine alone unless told: {scheme}:// has no such limit"
        ));
    }
    match (scheme.as_str(), security) {
        ("ws" | "rdma", Security::ServerTls | Security::MutualTls) => {
            return Err(format!(
                "{scheme}:// carries no TLS, and the link is {}: pass --security none{}",
                security.name(),
                if scheme == "ws" {
                    ", or listen on wss://"
                } else {
                    ""
                }
            ));
        }
        ("wss" | "tls", Security::None) => {
            return Err(format!(
                "{scheme}:// runs TLS: pass --security mutual-tls, or listen on {}://",
                if scheme == "wss" { "ws" } else { "tcp" }
            ));
        }
        (_, Security::ServerTls) if a.key_file.is_none() && a.token_file.is_none() => {
            return Err(
                "server TLS proves clients by the key or a token: pass --key-file or --token-file"
                    .to_string(),
            );
        }
        (_, Security::None) if a.token_file.is_some() => {
            return Err(
                "--token-file is for server-tls and mutual-tls: with no TLS a token adds nothing to the key's proof and may cross in the clear; prove clients by --key-file"
                    .to_string(),
            );
        }
        _ => {}
    }
    let server = Server::new(registry, kinds, options(&a, security.trust(local))?);
    say_refreshed(&server.refresh());
    if let Some(every) = a.refresh {
        let s = server.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(every);
                say_refreshed(&s.refresh());
            }
        });
    }
    if a.stdio {
        let link = server
            .serve(guatiao_source_remote::transport::child::stdio())
            .map_err(|e| e.to_string())?;
        while link.alive() {
            std::thread::sleep(Duration::from_millis(50));
        }
        return Ok(());
    }
    let url = a.listen.as_deref().unwrap_or_default();
    let (scheme, address) = url
        .split_once("://")
        .ok_or_else(|| format!("--listen takes scheme://address, not `{url}`"))?;
    let _ = address;
    #[cfg(not(any(feature = "tcp", feature = "local")))]
    let _ = (a.max_handshakes, a.max_handshakes_of_an_address);
    #[cfg(any(feature = "tcp", feature = "local"))]
    let front = Front::new(server, a.max_handshakes, a.max_handshakes_of_an_address);
    let tls = security != Security::None;
    #[cfg(not(feature = "tls"))]
    if tls {
        return Err(format!(
            "{} is not in this build (guatiao-source-remote's `tls` feature)",
            security.name()
        ));
    }
    match scheme {
        #[cfg(feature = "tcp")]
        "tcp" if !tls => serve_tcp(&front, address, &a),
        #[cfg(feature = "ws")]
        "ws" => serve_ws(&front, address, &a),
        #[cfg(feature = "tls")]
        "tcp" | "tls" => serve_tls(&front, address, &a),
        #[cfg(all(feature = "ws", feature = "tls"))]
        "wss" => serve_wss(&front, address, &a),
        #[cfg(feature = "quic")]
        "quic" if !tls => serve_quic_trusted(&front, address, &a),
        #[cfg(feature = "quic")]
        "quic" => serve_quic(&front, address, &a),
        #[cfg(feature = "webtransport")]
        "https" => serve_wt(&front, address, &a),
        #[cfg(feature = "rdma")]
        "rdma" => serve_rdma(&front, address, &a),
        #[cfg(feature = "local")]
        "local" => serve_local(&front, address),
        #[cfg(feature = "shm")]
        "shm" => serve_shm(&front, address),
        other => Err(format!("`{other}://` is not a transport this build has")),
    }
}

/// Every listener's connections: a bounded number in their handshake,
/// seated by source address, and refusals reported sparingly.
#[cfg(any(feature = "tcp", feature = "local"))]
mod front {
    use alloc::sync::Arc;
    use core::net::IpAddr;
    use core::sync::atomic::{AtomicU8, AtomicU64, Ordering};
    use core::time::Duration;
    use std::collections::HashMap;
    use std::sync::{Mutex, PoisonError};
    use std::time::Instant;

    use cabuya::places::{Lobby, SeatLimits};
    use guatiao_source_remote::Server;
    use guatiao_source_remote::transport::Connection;

    /// Ends a connection from another thread.
    type Closer = Arc<dyn Fn() + Send + Sync>;

    /// A seated handshake's state: waiting, finished by its own thread, or
    /// ended for a newcomer.
    const WAITING: u8 = 0;
    const DONE: u8 = 1;
    const ENDED: u8 = 2;

    /// Whom a waiting handshake is counted for: a network source through
    /// [`SeatLimits::source`], or a number of its own for a local connection.
    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Source {
        Address(IpAddr),
        Own(u64),
    }

    /// How often one source's refusals are reported.
    const REPORT_EVERY: Duration = Duration::from_secs(60);

    /// Sources whose last report is remembered; past it, within one interval,
    /// a new source's refusals go unreported.
    const REMEMBERED: usize = 1024;

    /// Says one thing at most once per key per interval, counting what it
    /// kept quiet in between.
    struct Throttle {
        every: Duration,
        /// When each key was last reported, and how often it was quiet since.
        seen: HashMap<String, (Instant, u64)>,
    }

    impl Throttle {
        fn new(every: Duration) -> Throttle {
            Throttle {
                every,
                seen: HashMap::new(),
            }
        }

        /// `Some(quiet)` when `key` is to be reported now, `quiet` being how
        /// often it was held back since its last report.
        fn pass(&mut self, key: &str, now: Instant) -> Option<u64> {
            if let Some((said, quiet)) = self.seen.get_mut(key) {
                if now.duration_since(*said) < self.every {
                    *quiet += 1;
                    return None;
                }
                let held = *quiet;
                *said = now;
                *quiet = 0;
                return Some(held);
            }
            if self.seen.len() >= REMEMBERED {
                let every = self.every;
                self.seen
                    .retain(|_, (said, _)| now.duration_since(*said) < every);
                if self.seen.len() >= REMEMBERED {
                    return None;
                }
            }
            self.seen.insert(key.to_string(), (now, 0));
            Some(0)
        }
    }

    /// The first pause after a failed accept; each failure in a row doubles
    /// it, up to [`MOST_PAUSE`].
    const FIRST_PAUSE: Duration = Duration::from_millis(5);

    /// The longest pause between failed accepts.
    const MOST_PAUSE: Duration = Duration::from_secs(1);

    /// Accepts failing in a row (out of descriptors, say): reported once per
    /// interval, each followed by a pause that grows while they keep failing.
    struct Failing {
        throttle: Throttle,
        pause: Duration,
    }

    impl Failing {
        fn new(every: Duration) -> Failing {
            Failing {
                throttle: Throttle::new(every),
                pause: Duration::ZERO,
            }
        }

        /// Whether to report this failure (with how many went unreported
        /// since), and how long to pause before accepting again.
        fn failed(&mut self, now: Instant) -> (Option<u64>, Duration) {
            self.pause = (self.pause * 2).clamp(FIRST_PAUSE, MOST_PAUSE);
            (self.throttle.pass("accept", now), self.pause)
        }

        fn succeeded(&mut self) {
            self.pause = Duration::ZERO;
        }
    }

    /// What every listener hands its connections to: a thread each for the
    /// handshake, seated by source address, and refusals reported sparingly.
    pub(super) struct Front {
        pub(super) server: Server,
        lobby: Lobby<Source>,
        next_own: AtomicU64,
        /// Refused sources, by address.
        said: Mutex<Throttle>,
        /// Waiting connections ended for a newcomer, and threads that would
        /// not start: apart, so many sources cannot silence them.
        crowded: Mutex<Throttle>,
        /// The listener's own failures.
        failing: Mutex<Failing>,
    }

    /// A peer's words with every `host:port` cut to its host: what a
    /// source's reports are keyed by.
    fn without_port(peer: &str) -> String {
        let host = |word: &'_ str| match word.rsplit_once(':') {
            Some((host, port))
                if !host.is_empty()
                    && !port.is_empty()
                    && port.bytes().all(|b| b.is_ascii_digit()) =>
            {
                host.to_string()
            }
            _ => word.to_string(),
        };
        peer.split(' ').map(host).collect::<Vec<_>>().join(" ")
    }

    fn since(quiet: u64) -> String {
        if quiet == 0 {
            String::new()
        } else {
            format!(" ({quiet} more since the last report)")
        }
    }

    impl Front {
        pub(super) fn new(server: Server, max: usize, max_of_a_source: usize) -> Arc<Front> {
            let mut limits = SeatLimits::default();
            limits.total = max;
            limits.of_a_source = max_of_a_source;
            Arc::new(Front {
                server,
                lobby: Lobby::new(limits),
                next_own: AtomicU64::new(0),
                said: Mutex::new(Throttle::new(REPORT_EVERY)),
                crowded: Mutex::new(Throttle::new(REPORT_EVERY)),
                failing: Mutex::new(Failing::new(REPORT_EVERY)),
            })
        }

        /// The lobby source for `address`, or a unique source when there is no
        /// network address (local and shared-memory connections).
        fn source(&self, address: Option<IpAddr>) -> Source {
            match address {
                Some(ip) => Source::Address(self.lobby.limits().source(ip)),
                None => Source::Own(self.next_own.fetch_add(1, Ordering::Relaxed)),
            }
        }

        /// After an accept failed: reports it sparingly, then pauses, longer
        /// while accepts keep failing.
        pub(super) fn accept_failed(&self, e: &std::io::Error) {
            let (report, pause) = self
                .failing
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .failed(Instant::now());
            if let Some(quiet) = report {
                eprintln!("guatiao-remote-server: accept: {e}{}", since(quiet));
            }
            std::thread::sleep(pause);
        }

        /// After an accept succeeded: the next failure pauses briefly again.
        pub(super) fn accepted(&self) {
            self.failing
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .succeeded();
        }

        /// Prints `words(quiet)` unless `key` was reported within the interval.
        fn say(&self, to: &Mutex<Throttle>, key: &str, words: impl FnOnce(u64) -> String) {
            let pass = to
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pass(key, Instant::now());
            if let Some(quiet) = pass {
                eprintln!("guatiao-remote-server: {}", words(quiet));
            }
        }

        /// Seats `conn` in the handshake lobby and serves it on a thread of
        /// its own; when the lobby or its source is full, a waiting connection
        /// gives way to it.
        pub(super) fn take(self: &Arc<Self>, mut conn: Connection, address: Option<IpAddr>) {
            let peer = conn.peer.clone();
            let close: Option<Closer> = conn.closer.take().map(Arc::from);
            if let Some(close) = &close {
                let shared = Arc::clone(close);
                conn.closer = Some(Box::new(move || shared()));
            }
            let state = Arc::new(AtomicU8::new(WAITING));
            let ending = Arc::clone(&state);
            let front = Arc::clone(self);
            let ended_peer = peer.clone();
            let seat = self.lobby.enter(self.source(address), move || {
                if ending
                    .compare_exchange(WAITING, ENDED, Ordering::AcqRel, Ordering::Acquire)
                    .is_err()
                {
                    return;
                }
                if let Some(close) = close {
                    // Some transports' closers (QUIC, WebSocket, WebTransport
                    // once their stream is open) wait on the peer, and
                    // `Lobby::enter` requires `end` not to block.
                    let fallback = Arc::clone(&close);
                    if std::thread::Builder::new()
                        .name("guatiao-remote-close".to_string())
                        .spawn(move || close())
                        .is_err()
                    {
                        fallback();
                    }
                }
                front.say(&front.crowded, "handshakes", |quiet| {
                    format!(
                        "ended waiting handshake from {ended_peer} for a newcomer{}",
                        since(quiet)
                    )
                });
            });
            let front = Arc::clone(self);
            let started = std::thread::Builder::new().spawn(move || {
                if state.load(Ordering::Acquire) == ENDED {
                    drop(conn);
                    drop(seat);
                    return;
                }
                let served = front.server.serve(conn);
                let evicted = state
                    .compare_exchange(WAITING, DONE, Ordering::AcqRel, Ordering::Acquire)
                    .is_err();
                // The handshake is over either way: its seat is free.
                drop(seat);
                match served {
                    Ok(link) if evicted => link.end(),
                    Ok(_) => {}
                    Err(e) if !evicted => {
                        front.say(&front.said, &without_port(&peer), |quiet| {
                            format!("a link from {peer} was refused: {e}{}", since(quiet))
                        });
                    }
                    Err(_) => {}
                }
            });
            if let Err(e) = started {
                self.say(&self.crowded, "threads", |quiet| {
                    format!("no thread for a connection: {e}{}", since(quiet))
                });
            }
        }

        /// Reports a source the access control list denied.
        #[cfg(feature = "tcp")]
        pub(super) fn denied(&self, source: core::net::SocketAddr) {
            let ip = source.ip().to_string();
            self.say(&self.said, &ip, |quiet| {
                format!("the access control list denies {ip}{}", since(quiet))
            });
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_source_is_reported_once_per_interval_with_what_was_held_back() {
            let mut t = Throttle::new(Duration::from_secs(60));
            let start = Instant::now();
            assert_eq!(t.pass("192.0.2.1", start), Some(0));
            for s in 1..=5 {
                assert_eq!(t.pass("192.0.2.1", start + Duration::from_secs(s)), None);
            }
            assert_eq!(
                t.pass("192.0.2.2", start),
                Some(0),
                "another source is its own"
            );
            assert_eq!(
                t.pass("192.0.2.1", start + Duration::from_secs(60)),
                Some(5)
            );
            assert_eq!(t.pass("192.0.2.1", start + Duration::from_secs(61)), None);
        }

        #[test]
        fn past_the_sources_it_remembers_a_new_one_goes_unreported_until_old_ones_expire() {
            let mut t = Throttle::new(Duration::from_secs(60));
            let start = Instant::now();
            for i in 0..REMEMBERED {
                assert_eq!(t.pass(&format!("s{i}"), start), Some(0));
            }
            assert_eq!(t.pass("late", start + Duration::from_secs(1)), None);
            assert_eq!(t.seen.len(), REMEMBERED);
            assert_eq!(t.pass("late", start + Duration::from_secs(60)), Some(0));
            assert_eq!(t.seen.len(), 1, "the expired sources were let go");
        }

        #[test]
        fn accepts_failing_in_a_row_are_reported_once_and_pause_longer_each_time() {
            let mut f = Failing::new(Duration::from_secs(60));
            let start = Instant::now();
            let (report, pause) = f.failed(start);
            assert_eq!((report, pause), (Some(0), FIRST_PAUSE));
            let mut reports = 0;
            let mut last = pause;
            for i in 1..1000 {
                let (report, pause) = f.failed(start + Duration::from_millis(i));
                reports += usize::from(report.is_some());
                assert!(pause >= last && pause <= MOST_PAUSE, "{pause:?}");
                last = pause;
            }
            assert_eq!(reports, 0, "reported once within the interval");
            assert_eq!(last, MOST_PAUSE);
            assert_eq!(
                f.failed(start + Duration::from_secs(60)).0,
                Some(999),
                "the next report counts what was held back"
            );
            f.succeeded();
            assert_eq!(f.failed(start + Duration::from_secs(61)).1, FIRST_PAUSE);
        }

        #[test]
        fn a_report_is_keyed_by_the_address_without_its_port() {
            assert_eq!(without_port("tcp 192.0.2.1:7000"), "tcp 192.0.2.1");
            assert_eq!(without_port("tls [2001:db8::1]:443"), "tls [2001:db8::1]");
            assert_eq!(
                without_port("local /run/guatiao.sock"),
                "local /run/guatiao.sock"
            );
            assert_eq!(without_port(r"local \\.\pipe\x"), r"local \\.\pipe\x");
            assert_eq!(
                without_port("rdma 192.0.2.1:7000 through mlx5_0"),
                "rdma 192.0.2.1 through mlx5_0"
            );
        }

        #[test]
        fn sources_group_ipv6_by_64_and_keep_local_connections_apart() {
            let registry = guatiao::library::Registry::new("test", "0.0");
            let server = Server::new(
                registry,
                guatiao_source_remote::Kinds::new(),
                guatiao_source_remote::LinkOptions::new(guatiao_source_remote::Trust::Local),
            );
            let front = Front::new(server, 64, 32);
            let addr = |s: &str| Some(s.parse::<IpAddr>().unwrap());
            assert_eq!(
                front.source(addr("2001:db8:1:2:3::4")),
                front.source(addr("2001:db8:1:2:ffff::1"))
            );
            assert_ne!(
                front.source(addr("2001:db8:1:2::1")),
                front.source(addr("2001:db8:1:3::1"))
            );
            assert_eq!(
                front.source(addr("::ffff:192.0.2.1")),
                front.source(addr("192.0.2.1"))
            );
            assert_ne!(front.source(None), front.source(None));
        }

        #[cfg(feature = "tcp")]
        #[test]
        fn peer_address_reads_network_peers_and_leaves_local_alone() {
            assert_eq!(
                super::super::peer_address("tcp 127.0.0.1:7000"),
                Some("127.0.0.1".parse().unwrap())
            );
            assert_eq!(
                super::super::peer_address("tls [2001:db8:1:2::1]:443"),
                Some("2001:db8:1:2::1".parse().unwrap())
            );
            assert_eq!(
                super::super::peer_address("quic 192.0.2.5:7000"),
                Some("192.0.2.5".parse().unwrap())
            );
            assert_eq!(
                super::super::peer_address("https [::1]:8443"),
                Some("::1".parse().unwrap())
            );
            assert_eq!(
                super::super::peer_address("rdma 192.0.2.1:7000 through mlx5_0"),
                Some("192.0.2.1".parse().unwrap())
            );
            assert_eq!(super::super::peer_address("local /run/guatiao.sock"), None);
            assert_eq!(super::super::peer_address(r"local \\.\pipe\x"), None);
        }
    }
}

/// The access control list `--acl` and `--range` name, if they name one.
#[cfg(feature = "tcp")]
fn named_acl(a: &Args) -> Result<Option<guatiao_source_remote::acl::Acl>, String> {
    use guatiao_source_remote::acl::{Acl, Action, Rule};
    let mut acl = match &a.acl {
        Some(path) => Some(
            guatiao_source_remote::config::acl_of(&document(path)?)
                .map_err(|e| format!("{}: {}", path.display(), e.message()))?,
        ),
        None => None,
    };
    if !a.ranges.is_empty() {
        let acl = acl.get_or_insert_with(Acl::default);
        for range in &a.ranges {
            let source = range.parse().map_err(|e| format!("--range {range}: {e}"))?;
            acl.push(Rule::new(Action::Permit, source));
        }
    }
    Ok(acl)
}

/// An access control list on one line, for the line a server starts with.
#[cfg(feature = "tcp")]
fn listing(acl: &guatiao_source_remote::acl::Acl) -> String {
    acl.to_string().trim_end().replace('\n', "; ")
}

/// The trusted level's access control list: one must be named, since the
/// default denies every peer.
#[cfg(feature = "tcp")]
fn trusted_acl(
    server: &Server,
    scheme: &str,
    a: &Args,
) -> Result<guatiao_source_remote::acl::Acl, String> {
    if server.options().trust() != Trust::Trusted {
        return Err(format!(
            "{scheme}:// with no TLS serves the trusted level: pass --security none"
        ));
    }
    named_acl(a)?.ok_or_else(|| {
        format!("{scheme}:// admits the peers --range or --acl names: with neither, every peer would be closed unread")
    })
}

/// The peer's network address from `Connection::peer` (`"<scheme> <addr>..."`),
/// when it names one.
#[cfg(feature = "tcp")]
fn peer_address(peer: &str) -> Option<core::net::IpAddr> {
    peer.split_whitespace()
        .nth(1)
        .and_then(|word| word.parse::<core::net::SocketAddr>().ok())
        .map(|addr| addr.ip())
}

/// Hands every connection `accept` admits to `front`.
#[cfg(feature = "tcp")]
fn serve_accepted(
    front: &alloc::sync::Arc<Front>,
    accept: impl Fn() -> std::io::Result<guatiao_source_remote::transport::tcp::Accepted>,
) -> Result<(), String> {
    use guatiao_source_remote::transport::tcp::Accepted;
    loop {
        match accept() {
            Ok(accepted) => {
                front.accepted();
                match accepted {
                    Accepted::Connection(conn) => {
                        let address = peer_address(&conn.peer);
                        front.take(conn, address);
                    }
                    Accepted::Refused(peer) => front.denied(peer),
                    _ => {}
                }
            }
            Err(e) => front.accept_failed(&e),
        }
    }
}

#[cfg(feature = "tcp")]
fn serve_tcp(front: &alloc::sync::Arc<Front>, address: &str, a: &Args) -> Result<(), String> {
    use guatiao_source_remote::transport::tcp::TcpListen;
    let server = &front.server;
    let acl = trusted_acl(server, "tcp", a)?;
    let said = listing(&acl);
    let listener = TcpListen::bind(address, acl).map_err(|e| e.to_string())?;
    eprintln!(
        "guatiao-remote-server: serving tcp://{} admitting {said}",
        listener.local_addr().map_err(|e| e.to_string())?,
    );
    serve_accepted(front, || listener.accept())
}

#[cfg(feature = "ws")]
fn serve_ws(front: &alloc::sync::Arc<Front>, address: &str, a: &Args) -> Result<(), String> {
    use guatiao_source_remote::transport::ws::WsListen;
    let acl = trusted_acl(&front.server, "ws", a)?;
    let said = listing(&acl);
    let listener = if a.plain_beyond_loopback {
        WsListen::bind_beyond_loopback(address, acl)
    } else {
        WsListen::bind(address, acl)
    }
    .map_err(|e| e.to_string())?;
    eprintln!(
        "guatiao-remote-server: serving ws://{} admitting {said}",
        listener.local_addr().map_err(|e| e.to_string())?,
    );
    if listener.plain_beyond_loopback() {
        eprintln!(
            "guatiao-remote-server: differs from the modern profile: plain_beyond_loopback = true (modern: false)"
        );
    }
    serve_accepted(front, || listener.accept())
}

/// The secure level's configuration the options name: identity, pins,
/// policy and access control list, and the list in words.
#[cfg(feature = "tls")]
fn secure_config(
    server: &Server,
    scheme: &str,
    a: &Args,
) -> Result<
    (
        guatiao_source_remote::transport::tls::TlsConfig,
        String,
        String,
    ),
    String,
> {
    use guatiao_source_remote::config::{policy_of, tls_config_of};
    use guatiao_source_remote::transport::tls::{Identity, PeerId, Policy, TlsConfig};
    let mutual = match server.options().trust() {
        Trust::Secure => true,
        Trust::ServerTls => false,
        _ => {
            return Err(format!(
                "{scheme}:// with TLS serves mutual TLS or server TLS: pass --security mutual-tls or server-tls"
            ));
        }
    };
    if !mutual && !a.pins.is_empty() {
        return Err("server TLS asks clients for no certificate: leave out --pin".to_string());
    }
    let mut config = match (&a.state_dir, &a.identity) {
        (Some(_), Some(_)) => {
            return Err("name --state-dir or --identity, not both".to_string());
        }
        // It presents certificates it makes: this one is never shown.
        (None, None) if scheme == "https" => {
            TlsConfig::new(Identity::generate().map_err(|e| e.to_string())?)
        }
        (None, None) => {
            return Err(format!(
                "{scheme}:// needs an identity: --state-dir DIR or --identity PATH"
            ));
        }
        // Read as a source's configuration reads `state_dir` or
        // `identity_file`.
        (dir, file) => {
            let mut map = Map::new();
            if let Some(dir) = dir {
                map.set("state_dir", path_text(dir).as_str());
            }
            if let Some(file) = file {
                map.set("identity_file", path_text(file).as_str());
            }
            tls_config_of(&map, Security::MutualTls).map_err(|e| e.message().to_string())?
        }
    };
    let pins = a
        .pins
        .iter()
        .map(|p| {
            p.parse::<PeerId>()
                .map_err(|_| format!("--pin `{p}` is not a fingerprint"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    config = config.pins(pins);
    let mut policy = match &a.policy {
        Some(path) => policy_of(&document(path)?)
            .map_err(|e| format!("{}: {}", path.display(), e.message()))?,
        None => Policy::modern(),
    };
    if let Some(acl) = named_acl(a)? {
        if policy.acl.is_some() {
            return Err(
                "the policy names an access control list: leave out --acl and --range".to_string(),
            );
        }
        policy.acl = Some(acl);
    }
    let said = policy
        .acl
        .as_ref()
        .map_or_else(|| "every source".to_string(), listing);
    config = config.policy(policy);
    let trusting = if !mutual {
        config = config.server_tls();
        match (&a.key_file, &a.token_file) {
            (Some(_), Some(_)) => "clients by the key and a token (server TLS)",
            (None, Some(_)) => "clients by a token (server TLS)",
            _ => "clients by the key (server TLS)",
        }
        .to_string()
    } else if !a.pins.is_empty() {
        format!("{} pinned clients", a.pins.len())
    } else {
        "the trust store's clients".to_string()
    };
    let trusting = if mutual && a.token_file.is_some() {
        format!("{trusting} presenting a token")
    } else {
        trusting
    };
    Ok((config, trusting, said))
}

/// The line a secure server starts with, then each setting of its policy
/// that differs from the modern profile.
#[cfg(feature = "tls")]
fn say_serving(
    url: &str,
    config: &guatiao_source_remote::transport::tls::TlsConfig,
    trusting: &str,
    said: &str,
) {
    eprintln!(
        "guatiao-remote-server: serving {url} as {}, trusting {trusting}, admitting {said}",
        config.fingerprint(),
    );
    for w in config.tls_differences() {
        eprintln!(
            "guatiao-remote-server: differs from the modern profile: {} = {} (modern: {})",
            w.setting, w.value, w.modern
        );
    }
}

#[cfg(feature = "tls")]
fn serve_tls(front: &alloc::sync::Arc<Front>, address: &str, a: &Args) -> Result<(), String> {
    use guatiao_source_remote::transport::tls::TlsListen;
    let (config, trusting, said) = secure_config(&front.server, "tls", a)?;
    let listener = TlsListen::bind(address, &config).map_err(|e| e.to_string())?;
    let at = listener.local_addr().map_err(|e| e.to_string())?;
    say_serving(&format!("tls://{at}"), &config, &trusting, &said);
    serve_accepted(front, || listener.accept())
}

#[cfg(feature = "quic")]
fn serve_quic(front: &alloc::sync::Arc<Front>, address: &str, a: &Args) -> Result<(), String> {
    use guatiao_source_remote::transport::quic::QuicListen;
    let (config, trusting, said) = secure_config(&front.server, "quic", a)?;
    let listener = QuicListen::bind(address, &config).map_err(|e| e.to_string())?;
    let at = listener.local_addr().map_err(|e| e.to_string())?;
    say_serving(&format!("quic://{at}"), &config, &trusting, &said);
    serve_accepted(front, || listener.accept())
}

#[cfg(feature = "quic")]
fn serve_quic_trusted(
    front: &alloc::sync::Arc<Front>,
    address: &str,
    a: &Args,
) -> Result<(), String> {
    use guatiao_source_remote::transport::quic::QuicListen;
    let acl = trusted_acl(&front.server, "quic", a)?;
    let said = listing(&acl);
    let listener = QuicListen::bind_trusted(address, acl).map_err(|e| e.to_string())?;
    eprintln!(
        "guatiao-remote-server: serving quic://{} with no certificate checked, admitting {said}",
        listener.local_addr().map_err(|e| e.to_string())?,
    );
    serve_accepted(front, || listener.accept())
}

/// WebTransport at the security `--security` names. Unless `--identity`
/// or `--state-dir` names a certificate, it presents ones it makes, a new
/// one every
/// [`ROTATE_EVERY`](guatiao_source_remote::transport::webtransport::ROTATE_EVERY),
/// and says (and writes to `--hashes-file`) the hashes a page pins.
#[cfg(feature = "webtransport")]
fn serve_wt(front: &alloc::sync::Arc<Front>, address: &str, a: &Args) -> Result<(), String> {
    use guatiao_source_remote::transport::tls::{Identity, storage::Folder};
    use guatiao_source_remote::transport::webtransport::{ROTATE_EVERY, WtListen};
    let trusted = front.server.options().trust() == Trust::Trusted;
    let listener = if trusted {
        let acl = trusted_acl(&front.server, "https", a)?;
        let said = listing(&acl);
        let listener = WtListen::bind_trusted(address, acl).map_err(|e| e.to_string())?;
        eprintln!(
            "guatiao-remote-server: serving https://{}/ (WebTransport) with no certificate checked, admitting {said}",
            listener.local_addr().map_err(|e| e.to_string())?,
        );
        listener
    } else {
        let (config, trusting, said) = secure_config(&front.server, "https", a)?;
        let listener = WtListen::bind(address, &config).map_err(|e| e.to_string())?;
        eprintln!(
            "guatiao-remote-server: serving https://{}/ (WebTransport), trusting {trusting}, admitting {said}",
            listener.local_addr().map_err(|e| e.to_string())?,
        );
        for w in config.tls_differences() {
            eprintln!(
                "guatiao-remote-server: differs from the modern profile: {} = {} (modern: {})",
                w.setting, w.value, w.modern
            );
        }
        listener
    };
    let listener = match (&a.identity, &a.state_dir) {
        // With TLS the configuration already presents the one named.
        (Some(_), _) | (None, Some(_)) if !trusted => listener,
        (Some(path), _) => {
            let (folder, name) =
                Folder::of_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let identity = Identity::open_or_create(&folder, &name)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            listener.presenting(identity).map_err(|e| e.to_string())?
        }
        _ => listener.rotating(ROTATE_EVERY).map_err(|e| e.to_string())?,
    };
    let listener = alloc::sync::Arc::new(listener);
    let mut said = Vec::new();
    publish_hashes(&listener, a.hashes_file.as_deref(), &mut said)?;
    let watching = alloc::sync::Arc::clone(&listener);
    let file = a.hashes_file.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(60));
            if let Err(e) = publish_hashes(&watching, file.as_deref(), &mut said) {
                eprintln!("guatiao-remote-server: {e}");
            }
        }
    });
    serve_accepted(front, || listener.accept())
}

/// Says the hashes a page pins when they differ from `said`, and writes
/// them to `file` (whole, through a file beside it).
#[cfg(feature = "webtransport")]
fn publish_hashes(
    listener: &guatiao_source_remote::transport::webtransport::WtListen,
    file: Option<&std::path::Path>,
    said: &mut Vec<String>,
) -> Result<(), String> {
    let hashes: Vec<String> = listener
        .certificate_hashes()
        .map_err(|e| e.to_string())?
        .iter()
        .map(|h| h.canonical())
        .collect();
    if *said == hashes {
        return Ok(());
    }
    if let Some(file) = file {
        let quoted: Vec<String> = hashes.iter().map(|h| format!("\"{h}\"")).collect();
        let fresh = file.with_extension("partial");
        std::fs::write(&fresh, format!("[{}]\n", quoted.join(", ")))
            .and_then(|()| std::fs::rename(&fresh, file))
            .map_err(|e| format!("{}: {e}", file.display()))?;
    }
    // Said once the file holds them, so whoever reads the line finds them.
    eprintln!(
        "guatiao-remote-server: certificate hashes {}",
        hashes.join(" ")
    );
    *said = hashes;
    Ok(())
}

#[cfg(all(feature = "ws", feature = "tls"))]
fn serve_wss(front: &alloc::sync::Arc<Front>, address: &str, a: &Args) -> Result<(), String> {
    use guatiao_source_remote::transport::ws::WsListen;
    let (config, trusting, said) = secure_config(&front.server, "wss", a)?;
    let listener = WsListen::bind_tls(address, &config).map_err(|e| e.to_string())?;
    let at = listener.local_addr().map_err(|e| e.to_string())?;
    say_serving(&format!("wss://{at}"), &config, &trusting, &said);
    serve_accepted(front, || listener.accept())
}

#[cfg(feature = "rdma")]
fn serve_rdma(front: &alloc::sync::Arc<Front>, address: &str, a: &Args) -> Result<(), String> {
    use guatiao_source_remote::transport::rdma::{RdmaListen, RdmaPort};
    let acl = trusted_acl(&front.server, "rdma", a)?;
    let said = listing(&acl);
    let port = a
        .rdma_device
        .as_deref()
        .map_or_else(RdmaPort::first, RdmaPort::named);
    let listener = RdmaListen::bind(address, acl)
        .map_err(|e| e.to_string())?
        .port(port);
    eprintln!(
        "guatiao-remote-server: serving rdma://{} admitting {said}",
        listener.local_addr().map_err(|e| e.to_string())?,
    );
    serve_accepted(front, || listener.accept())
}

#[cfg(feature = "local")]
fn serve_local(front: &alloc::sync::Arc<Front>, name: &str) -> Result<(), String> {
    use guatiao_source_remote::transport::local::LocalListen;
    if front.server.options().trust() != Trust::Local {
        return Err("local:// runs with no TLS: leave --security out".to_string());
    }
    let listener = LocalListen::bind(name).map_err(|e| format!("{name}: {e}"))?;
    eprintln!("guatiao-remote-server: serving local://{name}");
    loop {
        match listener.accept() {
            Ok(conn) => {
                front.accepted();
                front.take(conn, None);
            }
            Err(e) => front.accept_failed(&e),
        }
    }
}

#[cfg(feature = "shm")]
fn serve_shm(front: &alloc::sync::Arc<Front>, name: &str) -> Result<(), String> {
    use guatiao_source_remote::transport::shm::ShmListen;
    if front.server.options().trust() != Trust::Local {
        return Err("shm:// runs with no TLS: leave --security out".to_string());
    }
    let listener = ShmListen::bind(name).map_err(|e| format!("{name}: {e}"))?;
    eprintln!("guatiao-remote-server: serving shm://{name}");
    loop {
        match listener.accept() {
            Ok(conn) => {
                front.accepted();
                front.take(conn, None);
            }
            Err(e) => front.accept_failed(&e),
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("guatiao-remote-server: {why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod parse_tests {
    use super::{MAX_HANDSHAKES, MAX_HANDSHAKES_OF_AN_ADDRESS, parse_from};

    fn parse(args: &[&str]) -> Result<super::Args, String> {
        parse_from(args.iter().map(|s| (*s).to_string()))
    }

    #[test]
    fn handshake_bounds_follow_the_defaults_and_refuse_invalid_values() {
        let a = parse(&["--stdio"]).unwrap();
        assert_eq!(a.max_handshakes, MAX_HANDSHAKES);
        assert_eq!(a.max_handshakes_of_an_address, MAX_HANDSHAKES_OF_AN_ADDRESS);

        let a = parse(&["--stdio", "--max-handshakes", "10"]).unwrap();
        assert_eq!(a.max_handshakes, 10);
        assert_eq!(a.max_handshakes_of_an_address, 10);

        let a = parse(&["--stdio", "--max-handshakes", "100"]).unwrap();
        assert_eq!(a.max_handshakes, 100);
        assert_eq!(a.max_handshakes_of_an_address, MAX_HANDSHAKES_OF_AN_ADDRESS);

        let a = parse(&[
            "--stdio",
            "--max-handshakes-of-an-address",
            "80",
            "--max-handshakes",
            "100",
        ])
        .unwrap();
        assert_eq!(a.max_handshakes, 100);
        assert_eq!(a.max_handshakes_of_an_address, 80);

        assert!(parse(&["--stdio", "--max-handshakes", "0"]).is_err());
        assert!(parse(&["--stdio", "--max-handshakes-of-an-address", "0"]).is_err());
        assert!(parse(&["--stdio", "--max-handshakes-of-an-address", "abc"]).is_err());
        assert!(parse(&["--stdio", "--max-handshakes-of-an-address", "65"]).is_err());
        assert!(
            parse(&[
                "--stdio",
                "--max-handshakes",
                "10",
                "--max-handshakes-of-an-address",
                "11",
            ])
            .is_err()
        );
    }
}
