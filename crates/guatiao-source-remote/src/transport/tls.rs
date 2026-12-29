// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! TLS over TCP through coqui-peer-tls: mutual TLS, or server TLS
//! ([`TlsConfig::server_tls`]), where the server alone presents a
//! certificate and the client proves itself inside the link (its key or a
//! token). TLS 1.3, and TLS 1.2 where the policy allows it. Each side
//! presenting a certificate is known by its fingerprint (`sha256:<hex>`):
//! fixed pins, or the peers a trust store has accepted. A server with a
//! store records a client it does not know, once the client has proved it
//! holds its key, as waiting there until an operator accepts it. A
//! listener admits peers by an access control list (the policy's `acl`):
//! by address before anything is read, and, applied by coqui-peer-tls, by
//! fingerprint as the client presents its certificate, before the store
//! sees it, so the store never records as waiting a client the list will
//! not admit.
//!
//! The link reads on one thread and writes from others, and a TLS state is
//! one object. The socket is read with no lock held; the state's lock is
//! held only to feed it what was read, to decrypt, and to encrypt. Records
//! leave in the order they were sealed, under a second lock a writer holds
//! across its socket write. Once the handshake is through the reader never
//! writes: what reading produces (a key update's answer) leaves with the
//! next write, so a write blocked on a peer that reads nothing never stops
//! the reader.

#![forbid(unsafe_code)]

use alloc::sync::Arc;
use core::net::SocketAddr;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::io::{self, IoSlice, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use coqui_peer::DriveError;
use coqui_peer::storage::Storage;
#[cfg(any(feature = "quic", feature = "webtransport"))]
use coqui_peer_tls::ServerConfigs;
use coqui_peer_tls::{
    Alpn, ClientAuth, ClientBuilder, PeerError, PeerServerVerifier, Pins, Refusal, ServerAuth,
    ServerBuilder, TlsHandshake, Trust,
};
use rustls::pki_types::ServerName;
use rustls::{AlertDescription, ClientConfig, ServerConfig};

/// Where identities and trust are kept: the `Storage` an application
/// implements, `Memory`, and `Folder`, which keeps records in files.
pub use coqui_peer::storage;
pub use coqui_peer_tls::{Identity, PeerId, Policy, Roots, TrustStore, WaitingEntry};

use super::stream::{StreamReader, StreamWriter};
use super::tcp::{Accepted, CONNECT_TIMEOUT, bind_address, dial};
use super::{Connect, Connection, FrameRead};
use crate::config::TlsDifference;
use crate::lock;

/// Every setting of `policy` that differs from the `modern` profile, as
/// coqui-peer-tls lists them.
pub(crate) fn differences_from_modern(policy: &Policy) -> Vec<TlsDifference> {
    policy
        .non_defaults_against(&Policy::modern())
        .into_iter()
        .map(|d| {
            TlsDifference::new(
                d.setting,
                bare(&d.value.to_string()),
                bare(&d.default.to_string()),
            )
        })
        .collect()
}

/// A setting as coqui-peer-tls shows it (`bool(true)`, `[TlsVersion(1.3)]`)
/// without its type names: `true`, `[1.3]`.
fn bare(shown: &str) -> String {
    let mut out = String::with_capacity(shown.len());
    let mut depth = 0usize;
    let mut name = String::new();
    for c in shown.chars() {
        match c {
            '(' if depth == 0 => {
                // What came since the last separator was a type name.
                name.clear();
                depth = 1;
            }
            '(' => {
                depth += 1;
                out.push(c);
            }
            ')' if depth > 1 => {
                depth -= 1;
                out.push(c);
            }
            ')' if depth == 1 => depth = 0,
            _ if depth > 0 => out.push(c),
            '[' | ']' | ',' | ' ' | '{' | '}' | ':' => {
                if name.is_empty() {
                    out.push(c);
                } else {
                    out.push_str(&name);
                    name.clear();
                    out.push(c);
                }
            }
            _ => name.push(c),
        }
    }
    out.push_str(&name);
    out
}

/// The application protocol both ends name and require, so a link never
/// completes with a TLS endpoint of something else.
pub(crate) const ALPN: &[u8] = b"guatiao-remote";

/// What a WebSocket over TLS names: the HTTP its upgrade is, as a
/// browser offers it (or nothing). The HELLO's magic names the protocol
/// there.
#[cfg(feature = "ws")]
pub(crate) const WEBSOCKET_ALPN: &[u8] = b"http/1.1";

/// The record [`TlsConfig::open`] keeps the identity in, and the file of a
/// `state_dir`.
pub const IDENTITY_FILE: &str = "identity.pem";

/// Raw bytes read from the socket at a time, at first.
const RAW_READ: usize = 64 << 10;

/// What a read that keeps filling its buffer grows it to: few large
/// reads instead of many small ones while a large frame streams in, which
/// on Windows quadrupled a transfer.
const RAW_READ_MAX: usize = 1 << 20;

/// `why` as an error of what the caller gave (`InvalidInput`).
pub(crate) fn invalid(why: impl core::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why.to_string())
}

/// A coqui-peer-tls error in words, with what lies under it: its own
/// words are generic ("storage or stream operation failed").
pub(crate) fn words(e: &PeerError) -> String {
    match core::error::Error::source(e) {
        Some(under) => format!("{e}: {under}"),
        None => e.to_string(),
    }
}

/// A configuration or verifier coqui-peer-tls could not build, in words:
/// a CA bundle it could not use is named as the roots' failure.
pub(crate) fn unbuilt(e: &PeerError) -> io::Error {
    match e {
        PeerError::CaFile { .. } => {
            invalid(format!("the roots (`roots`) cannot be used: {}", words(e)))
        }
        _ => invalid(words(e)),
    }
}

/// A configuration builder's failure, in words.
fn failed(e: impl core::fmt::Display) -> io::Error {
    invalid(e.to_string())
}

/// `name` as an application protocol coqui-peer-tls takes.
fn alpn_named(name: &[u8]) -> io::Result<Alpn> {
    Alpn::try_from(name).map_err(failed)
}

/// The rustls error under a handshake's failure, if that is what it is.
fn tls_error(e: &PeerError) -> Option<&rustls::Error> {
    match e {
        PeerError::Io(io) => io.get_ref()?.downcast_ref::<rustls::Error>(),
        _ => None,
    }
}

/// An access control list's rule by its number (the index counted in tens
/// from 10), or the list's default.
fn rule(index: Option<usize>) -> String {
    match index {
        Some(i) => format!("rule {}", (i + 1) * 10),
        None => "its default".to_string(),
    }
}

/// Why this side refused `whose` ("the client", "it"), in words naming
/// what to change: one wording for each of coqui-peer-tls's refusals.
pub(crate) fn refused(refusal: Refusal, whose: &str) -> String {
    match refusal {
        Refusal::NotPinned => {
            format!("{whose} is not pinned: its certificate's fingerprint matches none of the pins")
        }
        Refusal::NotAccepted => format!(
            "{whose} is not accepted: its certificate is not one the trust store has accepted"
        ),
        Refusal::ChainWhenPinned => format!(
            "{whose} presented a certificate chain: the policy holds a pinned peer to one certificate (`allow_chain_when_pinned`)"
        ),
        Refusal::NotTrusted => format!(
            "{whose} is not trusted: its certificate matches no pin, and no authority the roots (`roots`) hold issued it for a server"
        ),
        Refusal::NameMismatch => format!(
            "{whose} presented a certificate an authority the roots (`roots`) hold issued, but not for the name dialled"
        ),
        Refusal::PeerDenied { rule: index } => format!(
            "the access control list denies {whose} ({}): its certificate's fingerprint, from its address",
            rule(index)
        ),
        Refusal::AddressDenied { rule: index } => format!(
            "the access control list denies {whose} by its address ({})",
            rule(index)
        ),
        Refusal::AddressUnknown => format!(
            "{whose} is refused: the access control list decides by an address this connection does not tell"
        ),
        other => format!("{whose} is refused: {other}"),
    }
}

/// The host of `host:port` or `host` (an IPv6 address in brackets).
pub(crate) fn host_of(address: &str) -> &str {
    if let Some(rest) = address.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(rest);
    }
    match address.rsplit_once(':') {
        Some((host, _)) if !host.contains(':') => host,
        _ => address,
    }
}

/// The name a client dials `host` by, which a certificate the roots trust
/// must hold: a DNS name or an address. A pinned certificate is taken
/// whatever it names, so without roots a host no certificate could name
/// is dialled as coqui-peer-tls's placeholder name instead.
pub(crate) fn server_name(host: &str, by_roots: bool) -> io::Result<ServerName<'static>> {
    match ServerName::try_from(host.to_string()) {
        Ok(name) => Ok(name),
        Err(_) if !by_roots => Ok(coqui_peer_tls::default_server_name()),
        Err(_) => Err(invalid(format!(
            "`{host}` is not a name a certificate can hold, and the server is verified by the roots (`roots`): dial it by its DNS name or address"
        ))),
    }
}

/// A client's link refused by the server's certificate check, heard as the
/// alert `certificate_unknown` before anything else: `me` is the client's
/// fingerprint.
pub(crate) fn untrusted_client(me: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!(
            "the server does not trust this client, {me}: it refused its certificate (certificate_unknown), which is not pinned there or not yet accepted by its trust store, or its access control list refuses it; a server with a trust store keeps an unknown client waiting until an operator accepts it"
        ),
    )
}

/// A client's link refused by the server's access control list as its
/// hello arrived, heard as the alert `access_denied`: `server` names it.
pub(crate) fn address_refused(server: impl core::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!(
            "{server} refused the TLS handshake (access_denied): its access control list does not admit this client's address"
        ),
    )
}

/// A client's link the server ended before answering anything.
pub(crate) fn ended_before_answering(e: &io::Error, me: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!(
            "the server ended the link before answering ({e}): most likely it does not trust this client, {me}, or its access control list refuses it; a server with a trust store keeps an unknown client waiting until an operator accepts it"
        ),
    )
}

/// The client's refusal of the server at `addr`, dialled as `name`, in
/// words naming what to change.
pub(crate) fn untrusted_server(
    refusal: Refusal,
    addr: impl core::fmt::Display,
    name: &str,
) -> io::Error {
    let why = match refusal {
        Refusal::NameMismatch => format!(
            "its certificate was issued by an authority the roots (`roots`) hold, but not for `{name}`, the name dialled: connect by a name the certificate holds"
        ),
        other => refused(other, "it"),
    };
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("the server at {addr} is not one this client trusts: {why}"),
    )
}

/// The server's refusal of a client, in words naming what to change; `why`
/// when the handshake failed for another reason.
pub(crate) fn untrusted_by_server(
    refusal: Option<Refusal>,
    why: impl core::fmt::Display,
) -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        match refusal {
            Some(Refusal::NotAccepted) => format!(
                "{}; once it has proved its key it waits there, within the store's caps, until an operator accepts it",
                refused(Refusal::NotAccepted, "the client")
            ),
            Some(r) => refused(r, "the client"),
            None => format!("the client's TLS handshake failed: {why}"),
        },
    )
}

/// A handshake's failure as the words a person can act on: `refusal`
/// names a coqui-peer-tls error, the others are the transport's or the
/// deadline's.
fn handshake_failed(
    e: DriveError<PeerError>,
    refusal: impl FnOnce(&PeerError) -> io::Error,
) -> io::Error {
    match e {
        DriveError::Io(e) => e,
        DriveError::Handshake(e) => refusal(&e),
        DriveError::TimedOut => io::Error::new(
            io::ErrorKind::TimedOut,
            "the TLS handshake did not finish in time",
        ),
        other => io::Error::new(io::ErrorKind::InvalidData, other.to_string()),
    }
}

/// Refuses a handshake that did not agree on this protocol.
fn check_alpn(connection: &rustls::Connection) -> io::Result<()> {
    if connection.alpn_protocol() == Some(ALPN) {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the peer does not speak guatiao's remote protocol: the TLS handshake agreed no `guatiao-remote` application protocol",
        ))
    }
}

/// What one side of the secure level is: its identity, whom it trusts and
/// the TLS policy both are held to.
///
/// Trust is the fixed pins when any are given, else the peers the trust
/// store has accepted; a server with a store records a client it does not
/// know as waiting there. A client may also trust a server by the web PKI
/// ([`roots`](TlsConfig::roots)). TLS session resumption is off at both
/// ends unless the policy's `allow_resumption` keeps it, so a peer removed
/// from the store is refused at its next link.
#[derive(Clone)]
pub struct TlsConfig {
    identity: Identity,
    pins: Vec<PeerId>,
    store: Option<TrustStore>,
    /// The authorities a client verifies a server by, beside any pins.
    roots: Option<Roots>,
    policy: Policy,
    /// Takes any certificate whose key the peer proves: QUIC at no
    /// security, where TLS encrypts and the link's key proof decides.
    checks_nobody: bool,
    /// Whether both sides present a certificate; false at server TLS.
    mutual: bool,
}

impl core::fmt::Debug for TlsConfig {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TlsConfig")
            .field("fingerprint", &self.identity.fingerprint().canonical())
            .field("pins", &self.pins.len())
            .field("store", &self.store.is_some())
            .field("roots", &self.roots)
            .field("mutual", &self.mutual)
            .finish()
    }
}

impl TlsConfig {
    /// Presenting `identity`, under the modern policy (TLS 1.3 only),
    /// trusting no one yet.
    pub fn new(identity: Identity) -> TlsConfig {
        TlsConfig {
            identity,
            pins: Vec::new(),
            store: None,
            roots: None,
            policy: Policy::modern(),
            checks_nobody: false,
            mutual: true,
        }
    }

    /// A client's configuration at server TLS for a host with no identity
    /// of its own: it presents no certificate (it holds a generated one,
    /// never shown), and trusts the server its pins or store name.
    pub fn without_identity() -> io::Result<TlsConfig> {
        let identity = Identity::generate().map_err(|e| invalid(words(&e)))?;
        Ok(TlsConfig::new(identity).server_tls())
    }

    /// Server TLS rather than mutual TLS: as a server it presents its
    /// certificate and asks clients for none (they prove themselves inside
    /// the link, by the key or a token); as a client it presents none.
    /// Listed by [`tls_differences`](TlsConfig::tls_differences) as
    /// `client_auth`.
    pub fn server_tls(mut self) -> TlsConfig {
        self.mutual = false;
        self
    }

    /// Whether both sides present a certificate: false at server TLS.
    pub fn is_mutual(&self) -> bool {
        self.mutual
    }

    /// A generated identity that takes any peer's certificate: the TLS
    /// QUIC runs at no security, where only the link's key proof and the
    /// access control list decide.
    #[cfg_attr(not(feature = "quic"), allow(dead_code))]
    pub(crate) fn checking_nobody() -> io::Result<TlsConfig> {
        let identity = Identity::generate().map_err(|e| invalid(words(&e)))?;
        Ok(TlsConfig {
            checks_nobody: true,
            ..TlsConfig::new(identity)
        })
    }

    /// Whether it trusts certificates at all: false at no security.
    #[cfg_attr(not(feature = "quic"), allow(dead_code))]
    pub(crate) fn proves_peers(&self) -> bool {
        !self.checks_nobody
    }

    /// The identity in `storage`'s record [`IDENTITY_FILE`] (its
    /// certificate's chain kept), made there for its owner alone when
    /// absent, and the trust store in the same storage (`accepted/`,
    /// `waiting/`). The storage is the application's own, or one of
    /// [`storage`]'s.
    ///
    /// A `state_dir` setting's directory keeps its trust store under
    /// `peers/` instead, so this does not open one: give
    /// [`new`](TlsConfig::new) the identity in `Folder::at(dir)` and
    /// [`store`](TlsConfig::store) the trust in
    /// `Folder::at(dir.join("peers"))`.
    ///
    /// # Errors
    ///
    /// The storage's own error, unchanged; `InvalidInput` when the record is
    /// no identity.
    pub fn open(storage: impl Storage + 'static) -> io::Result<TlsConfig> {
        let identity = Identity::open_or_create(&storage, IDENTITY_FILE).map_err(|e| match e {
            PeerError::Io(e) => e,
            e => invalid(format!("{IDENTITY_FILE}: {}", words(&e))),
        })?;
        Ok(TlsConfig::new(identity).store(TrustStore::open(storage)))
    }

    /// Trusting exactly these fingerprints (added to any given before);
    /// with any, the store no longer decides trust.
    pub fn pins(mut self, pins: impl IntoIterator<Item = PeerId>) -> TlsConfig {
        self.pins.extend(pins);
        self
    }

    /// Trusting the peers `store` has accepted, unless pins are given.
    pub fn store(mut self, store: TrustStore) -> TlsConfig {
        self.store = Some(store);
        self
    }

    /// As a client, also trusting a server whose certificate one of
    /// `roots`' authorities issued for the name dialled, within its dates:
    /// the web PKI, as a browser trusts a site. A certificate the pins or
    /// the store name is still taken whatever it names. A CA bundle is
    /// [`Roots::bundle_file`] or [`Roots::bundle_pem`]; the operating
    /// system's authorities and verifier are `Roots::platform()` (feature
    /// `platform-roots`). A listener trusts clients by pins or a store
    /// alone.
    pub fn roots(mut self, roots: Roots) -> TlsConfig {
        self.roots = Some(roots);
        self
    }

    /// Whether a server is checked against roots: its name then matters.
    pub(crate) fn by_roots(&self) -> bool {
        self.roots.is_some() && !self.checks_nobody
    }

    /// Held to `policy` rather than the modern one.
    pub fn policy(mut self, policy: Policy) -> TlsConfig {
        self.policy = policy;
        self
    }

    /// The identity this side presents.
    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    /// This side's fingerprint: what a peer pins or accepts.
    pub fn fingerprint(&self) -> PeerId {
        self.identity.fingerprint()
    }

    /// The trust store, if one is given.
    pub fn trust_store(&self) -> Option<&TrustStore> {
        self.store.as_ref()
    }

    /// The policy both ends are held to.
    #[cfg_attr(not(feature = "quic"), allow(dead_code))]
    pub(crate) fn tls_policy(&self) -> &Policy {
        &self.policy
    }

    /// Every setting of the policy that differs from the `modern` profile
    /// (TLS 1.2 among them), its access control list's default included,
    /// and at server TLS `client_auth`; empty under the modern policy at
    /// mutual TLS.
    pub fn tls_differences(&self) -> Vec<TlsDifference> {
        let mut found = differences_from_modern(&self.policy);
        if !self.mutual {
            found.push(TlsDifference::new("client_auth", "none", "certificate"));
        }
        found
    }

    /// This side in a refusal's words: its fingerprint, or that it
    /// presents none.
    pub(crate) fn me(&self) -> String {
        if self.mutual {
            self.identity.fingerprint().canonical()
        } else {
            "which presents no certificate (server TLS)".to_string()
        }
    }

    /// The pins, else the store's accepted peers, if either is given.
    fn pinned(&self) -> Option<Pins> {
        if !self.pins.is_empty() {
            return Some(Pins::fixed(self.pins.iter().copied()));
        }
        self.store.clone().map(Pins::store)
    }

    /// Whom a client trusts as its server: the pins or the store, the
    /// roots, or either.
    pub(crate) fn server_trust(&self) -> io::Result<Trust> {
        if self.checks_nobody {
            return Ok(Trust::AnyWithKeyProof);
        }
        match (self.pinned(), self.roots.clone()) {
            (Some(pins), Some(roots)) => Ok(Trust::PinnedOrRoots { pins, roots }),
            (Some(pins), None) => Ok(Trust::Pinned(pins)),
            (None, Some(roots)) => Ok(Trust::Roots(roots)),
            (None, None) => Err(invalid(
                "the secure level names whom it trusts: fingerprints to pin, a trust store, or the roots (`roots`) a server's certificate is issued by",
            )),
        }
    }

    /// Whom a listener trusts as its clients: the pins or the store.
    pub(crate) fn client_trust(&self) -> io::Result<Trust> {
        if self.checks_nobody {
            return Ok(Trust::AnyWithKeyProof);
        }
        self.pinned().map(Trust::Pinned).ok_or_else(|| {
            invalid(if self.roots.is_some() {
                "a listener names the clients it trusts: fingerprints to pin, or a trust store (`roots` verify a server this side dials)"
            } else {
                "the secure level names whom it trusts: fingerprints to pin, or a trust store"
            })
        })
    }

    /// The verifier a client checks the server's certificate by.
    pub(crate) fn server_verifier(&self) -> io::Result<Arc<PeerServerVerifier>> {
        PeerServerVerifier::new(&self.server_trust()?, &self.policy).map_err(|e| unbuilt(&e))
    }

    /// How a listener treats a client's certificate: required and verified
    /// at mutual TLS, not asked for at server TLS.
    fn client_auth(&self) -> io::Result<ClientAuth> {
        if self.mutual {
            Ok(ClientAuth::Required(self.client_trust()?))
        } else {
            Ok(ClientAuth::None)
        }
    }

    pub(crate) fn client(&self) -> io::Result<Arc<ClientConfig>> {
        self.client_naming(ALPN)
    }

    /// A client configuration offering `alpn` alone.
    pub(crate) fn client_naming(&self, alpn: &[u8]) -> io::Result<Arc<ClientConfig>> {
        if self.policy.acl.is_some() {
            return Err(invalid(
                "the policy's `acl` admits peers to a listener; a client has none",
            ));
        }
        let builder = ClientBuilder::new()
            .server(ServerAuth::Verifier(self.server_verifier()?))
            .alpn([alpn_named(alpn)?])
            .policy(self.policy.clone());
        let built = if self.mutual {
            builder.identity(&self.identity).build()
        } else {
            builder.build()
        }
        .map_err(failed)?;
        Ok(Arc::new(built.config))
    }

    pub(crate) fn server(&self) -> io::Result<Arc<ServerConfig>> {
        self.server_naming(ALPN)
    }

    /// A server configuration naming `alpn` alone.
    pub(crate) fn server_naming(&self, alpn: &[u8]) -> io::Result<Arc<ServerConfig>> {
        let built = ServerBuilder::new()
            .identity(&self.identity)
            .client_auth(self.client_auth()?)
            .alpn([alpn_named(alpn)?])
            .policy(self.policy.clone())
            .build()
            .map_err(failed)?;
        Ok(Arc::new(built.config))
    }

    /// The server configurations of a listener presenting `identity` and
    /// naming `alpn`, one built for each connection's addresses: at mutual
    /// TLS verifying the client by [`client_trust`](TlsConfig::client_trust),
    /// at server TLS asking it for no certificate. All of them share the
    /// listener's session state, decide the policy's access control list
    /// from the connection's addresses and keep the refusal the handshake
    /// ended with.
    #[cfg(any(feature = "quic", feature = "webtransport"))]
    pub(crate) fn server_configs(
        &self,
        identity: &Identity,
        alpn: &[u8],
    ) -> io::Result<ServerConfigs> {
        ServerBuilder::new()
            .identity(identity)
            .client_auth(self.client_auth()?)
            .alpn([alpn_named(alpn)?])
            .policy(self.policy.clone())
            .configs()
            .map_err(failed)
    }

    /// Whether a listener of this configuration admits a client from
    /// `source` to `local` by its address, before anything is read: at
    /// server TLS a rule naming a fingerprint never matches, as no client
    /// presents a certificate.
    pub(crate) fn admits(&self, source: SocketAddr, local: SocketAddr) -> Result<(), Refusal> {
        if self.mutual && !self.checks_nobody {
            self.policy.admits_address(source, local)
        } else {
            self.policy.admits_anonymous(source, local)
        }
    }
}

/// The TLS state and the socket under it, shared by both halves.
struct Core {
    socket: TcpStream,
    /// `None` until the handshake is through (a server's runs on its
    /// first read).
    state: Mutex<Option<rustls::Connection>>,
    /// Held from taking records out of the state until they are on the
    /// socket, so they leave in order; the buffer they pass through. Taken
    /// before `state`, never after; the reader only tries it.
    sending: Mutex<Vec<u8>>,
    /// The peer's verified fingerprint, canonical.
    peer: OnceLock<String>,
    /// A client: this side's own fingerprint, to name in a refusal.
    client: Option<String>,
    /// Whether anything has come from the peer since the handshake: a
    /// client's link failing before that was refused by the server.
    heard: AtomicBool,
    /// Whether this side ended the link.
    closed: AtomicBool,
}

impl Core {
    fn new(socket: TcpStream, client: Option<String>) -> Core {
        Core {
            socket,
            state: Mutex::new(None),
            sending: Mutex::new(Vec::new()),
            peer: OnceLock::new(),
            client,
            heard: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        }
    }

    /// The session, and the peer it proved: none for a server's client at
    /// server TLS.
    fn open(&self, connection: rustls::Connection, peer: Option<&PeerId>) {
        *lock(&self.state) = Some(connection);
        if let Some(peer) = peer {
            let _ = self.peer.set(peer.canonical());
        }
    }

    /// A failure in words a person can act on. A client's link the server
    /// ends before saying anything was most likely refused at the server's
    /// end of the handshake: TLS 1.3 lets a client finish before the server
    /// has checked its certificate.
    fn explain(&self, e: io::Error) -> io::Error {
        use io::ErrorKind::{
            BrokenPipe, ConnectionAborted, ConnectionReset, InvalidData, UnexpectedEof,
        };
        let ended = matches!(
            e.kind(),
            BrokenPipe | ConnectionAborted | ConnectionReset | InvalidData | UnexpectedEof
        );
        let early = !self.heard.load(Ordering::Acquire) && !self.closed.load(Ordering::Acquire);
        let alert = e
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<rustls::Error>())
            .and_then(|tls| match tls {
                rustls::Error::AlertReceived(alert) => Some(*alert),
                _ => None,
            });
        match &self.client {
            // What the server's verifier sends when it refuses a certificate.
            Some(me) if early && alert == Some(AlertDescription::CertificateUnknown) => {
                untrusted_client(me)
            }
            // What its list answers a hello from an address it refuses.
            Some(_) if early && alert == Some(AlertDescription::AccessDenied) => {
                address_refused("the server")
            }
            Some(me) if ended && early => ended_before_answering(&e, me),
            _ => e,
        }
    }

    /// Ends the socket both ways, a read blocked on it included, with
    /// nothing more said.
    fn shut(&self) {
        self.closed.store(true, Ordering::Release);
        super::tcp::shut(&self.socket);
    }

    /// Seals `parts` and sends the records, one socket write per batch the
    /// state's buffer holds.
    fn send(&self, parts: &[&[u8]]) -> io::Result<()> {
        let mut out = lock(&self.sending);
        let mut parts = parts.iter().copied().filter(|p| !p.is_empty());
        let mut rest: &[u8] = parts.next().unwrap_or_default();
        loop {
            out.clear();
            {
                let mut state = lock(&self.state);
                let tls = state.as_mut().ok_or(io::ErrorKind::NotConnected)?;
                // The state seals what its buffer takes; past that, the
                // records go out and the rest follows.
                while !rest.is_empty() {
                    let n = tls.writer().write(rest)?;
                    if n == 0 {
                        break;
                    }
                    rest = &rest[n..];
                    if rest.is_empty() {
                        rest = parts.next().unwrap_or_default();
                    }
                }
                while tls.wants_write() {
                    tls.write_tls(&mut *out)?;
                }
            }
            if out.is_empty() {
                if rest.is_empty() {
                    break;
                }
                return Err(io::ErrorKind::WriteZero.into());
            }
            (&self.socket).write_all(&out)?;
            if rest.is_empty() {
                break;
            }
        }
        Ok(())
    }

    /// Sends what the state holds sealed and no write has taken yet: what
    /// reading produced.
    fn flush(&self) -> io::Result<()> {
        let mut out = lock(&self.sending);
        out.clear();
        {
            let mut state = lock(&self.state);
            let Some(tls) = state.as_mut() else {
                return Ok(());
            };
            while tls.wants_write() {
                tls.write_tls(&mut *out)?;
            }
        }
        if !out.is_empty() {
            (&self.socket).write_all(&out)?;
        }
        Ok(())
    }

    /// Tells the peer the link ends (when no write is in progress), then
    /// ends the socket both ways.
    fn close(&self) {
        self.closed.store(true, Ordering::Release);
        if let Ok(mut out) = self.sending.try_lock() {
            out.clear();
            if let Some(tls) = lock(&self.state).as_mut() {
                tls.send_close_notify();
                while tls.wants_write() {
                    if tls.write_tls(&mut *out).is_err() {
                        break;
                    }
                }
            }
            if !out.is_empty() {
                let _ = self
                    .socket
                    .set_write_timeout(Some(Duration::from_millis(100)));
                let _ = (&self.socket).write_all(&out);
            }
        }
        self.shut();
    }
}

/// A server's handshake, run on the serving thread's first read.
struct Pending {
    config: Arc<ServerConfig>,
    source: SocketAddr,
    local: SocketAddr,
    /// Whether the client presents a certificate: false at server TLS.
    mutual: bool,
}

impl Pending {
    fn run(self, core: &Core) -> io::Result<()> {
        // The connection's addresses decide the policy's list, by address
        // at the hello and by the certificate as the client presents it.
        let handshake = TlsHandshake::server(self.config, Some(self.source))
            .map_err(|e| invalid(words(&e)))?
            .local(self.local);
        // The bound the link set on a read bounds the whole handshake, its
        // writes included. The socket is shared with the closer, which may
        // end it from another thread, so the handshake runs on it by
        // reference.
        let bound = core.socket.read_timeout()?;
        let mut io = &core.socket;
        let completed = match bound {
            Some(bound) => {
                coqui_peer::complete_stream_until(handshake, &mut io, Instant::now() + bound)
            }
            None => coqui_peer::complete_stream(handshake, &mut io),
        };
        // The bounded driver clears both timeouts; the link's read bound stays.
        core.socket.set_read_timeout(bound)?;
        let completed = completed
            .map_err(|e| handshake_failed(e, |e| untrusted_by_server(e.refusal(), words(e))))?;
        // A mutual handshake names the client; at server TLS there is none.
        let (session, peer) = completed
            .finish_unauthenticated()
            .map_err(|e| untrusted_by_server(e.refusal(), words(&e)))?;
        let peer = peer.map(|p| p.fingerprint);
        if self.mutual && peer.is_none() {
            core.shut();
            return Err(untrusted_by_server(
                None,
                "the client presented no certificate",
            ));
        }
        if let Err(e) = check_alpn(&session) {
            core.shut();
            return Err(e);
        }
        core.open(session, peer.as_ref());
        Ok(())
    }
}

/// The reading half: plaintext out of records read from the socket.
struct TlsRead {
    core: Arc<Core>,
    pending: Option<Pending>,
    /// Bytes read from the socket; `raw[fed..filled]` are not yet in the
    /// state, which is fed only while it holds no plaintext.
    raw: Vec<u8>,
    fed: usize,
    filled: usize,
    /// The socket's end, told to the state.
    ended: bool,
}

/// Plaintext the state holds, if any: `None` while it needs more records.
fn plaintext(tls: &mut rustls::Connection, out: &mut [u8]) -> io::Result<Option<usize>> {
    match tls.reader().read(out) {
        Ok(n) => Ok(Some(n)),
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
        Err(e) => Err(e),
    }
}

impl TlsRead {
    fn read_plain(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if let Some(pending) = self.pending.take() {
            pending.run(&self.core)?;
        }
        loop {
            {
                let mut state = lock(&self.core.state);
                let tls = state.as_mut().ok_or(io::ErrorKind::NotConnected)?;
                loop {
                    if let Some(n) = plaintext(tls, out)? {
                        if n > 0 {
                            self.core.heard.store(true, Ordering::Release);
                        }
                        return Ok(n);
                    }
                    if self.fed == self.filled {
                        if !self.ended {
                            break;
                        }
                        // The socket ended without the peer's close_notify.
                        return Err(io::ErrorKind::UnexpectedEof.into());
                    }
                    self.fed += tls.read_tls(&mut &self.raw[self.fed..self.filled])?;
                    tls.process_new_packets()
                        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                }
            }
            // Read raw with no lock held: a writer seals meanwhile.
            let n = (&self.core.socket).read(&mut self.raw)?;
            if n == self.raw.len() && n < RAW_READ_MAX {
                self.raw.resize(n * 2, 0);
            }
            if n == 0 {
                self.ended = true;
                let mut state = lock(&self.core.state);
                if let Some(tls) = state.as_mut() {
                    let _ = tls.read_tls(&mut &[][..]);
                }
            }
            (self.fed, self.filled) = (0, n);
        }
    }
}

impl Read for TlsRead {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.read_plain(out).map_err(|e| self.core.explain(e))
    }
}

/// The frames of the reading half, and the peer the handshake proved.
struct TlsFrames {
    frames: StreamReader<TlsRead>,
    core: Arc<Core>,
}

impl FrameRead for TlsFrames {
    fn read_frame(&mut self, buf: &mut Vec<u8>, max: usize) -> io::Result<bool> {
        self.frames.read_frame(buf, max)
    }

    fn read_frame_in(
        &mut self,
        buf: &mut Vec<u8>,
        max: usize,
        room: &mut dyn FnMut(usize) -> Vec<u8>,
    ) -> io::Result<bool> {
        self.frames.read_frame_in(buf, max, room)
    }

    fn set_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        self.frames.set_timeout(timeout)
    }

    fn peer_id(&self) -> Option<String> {
        self.core.peer.get().cloned()
    }

    fn encrypted(&self) -> bool {
        true
    }
}

/// The writing half.
struct TlsWrite {
    core: Arc<Core>,
}

impl Write for TlsWrite {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.core.send(&[bytes]).map_err(|e| self.core.explain(e))?;
        Ok(bytes.len())
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> io::Result<usize> {
        let parts: Vec<&[u8]> = bufs.iter().map(|b| &**b).collect();
        self.core.send(&parts).map_err(|e| self.core.explain(e))?;
        Ok(parts.iter().map(|p| p.len()).sum())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.core.flush()
    }
}

fn connection(core: Core, pending: Option<Pending>, peer: String) -> io::Result<Connection> {
    let core = Arc::new(core);
    let closing = Arc::clone(&core);
    let shutting = Arc::clone(&core);
    let reader = StreamReader::with_timeout(
        TlsRead {
            core: Arc::clone(&core),
            pending,
            raw: vec![0; RAW_READ],
            fed: 0,
            filled: 0,
            ended: false,
        },
        |r: &TlsRead, t| r.core.socket.set_read_timeout(t),
    );
    Ok(Connection {
        reader: Box::new(TlsFrames {
            frames: reader,
            core: Arc::clone(&core),
        }),
        writer: Box::new(
            StreamWriter::with_shutdown(TlsWrite { core }, move || shutting.close())
                .bounded_by(|w: &mut TlsWrite, t| w.core.socket.set_write_timeout(t)),
        ),
        peer,
        closer: Some(Box::new(move || closing.shut())),
    })
}

/// Connects to a secure server at `host:port`: the handshake runs in
/// [`connect`](Connect::connect), so a server this side does not trust
/// fails it there.
#[derive(Clone)]
pub struct TlsConnect {
    address: String,
    config: Arc<ClientConfig>,
    me: String,
    timeout: Duration,
    /// Whether roots verify the server, so the name dialled matters.
    by_roots: bool,
}

impl core::fmt::Debug for TlsConnect {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TlsConnect")
            .field("address", &self.address)
            .field("as", &self.me)
            .finish()
    }
}

impl TlsConnect {
    /// To `address` (`host:port`), as `config` says, within
    /// [`CONNECT_TIMEOUT`] for the connect and the handshake each. The
    /// host is the name the server's certificate is checked for under
    /// [`roots`](TlsConfig::roots).
    pub fn new(address: &str, config: &TlsConfig) -> io::Result<TlsConnect> {
        server_name(host_of(address), config.by_roots())?;
        Ok(TlsConnect {
            address: address.to_string(),
            config: config.client()?,
            me: config.me(),
            timeout: CONNECT_TIMEOUT,
            by_roots: config.by_roots(),
        })
    }

    /// Within `timeout` per address tried, and again for the handshake.
    pub fn timeout(mut self, timeout: Duration) -> TlsConnect {
        self.timeout = timeout;
        self
    }

    /// A client handshake's failure, dialled as `name`, in words a person
    /// can act on.
    fn refusal(&self, e: &PeerError, addr: SocketAddr, name: &ServerName<'_>) -> io::Error {
        if let Some(refusal) = e.refusal() {
            return untrusted_server(refusal, addr, &name.to_str());
        }
        let (kind, why) = match tls_error(e) {
            // Its dates, its encoding or its signature.
            Some(rustls::Error::InvalidCertificate(why)) => (
                io::ErrorKind::PermissionDenied,
                format!(
                    "the server at {addr} presented a certificate this client refuses ({why:?})"
                ),
            ),
            Some(rustls::Error::AlertReceived(AlertDescription::AccessDenied)) => {
                return address_refused(format_args!("the server at {addr}"));
            }
            Some(rustls::Error::AlertReceived(alert)) => (
                io::ErrorKind::PermissionDenied,
                format!(
                    "the server at {addr} refused the TLS handshake ({alert:?}): it may not trust this client, {}",
                    self.me
                ),
            ),
            _ => (
                io::ErrorKind::InvalidData,
                format!("the TLS handshake with the server at {addr} failed"),
            ),
        };
        io::Error::new(kind, format!("{why}: {}", words(e)))
    }

    fn handshake(&self, socket: TcpStream, addr: SocketAddr) -> io::Result<Connection> {
        let core = self.established(socket, addr, host_of(&self.address))?;
        connection(core, None, format!("tls {addr}"))
    }

    /// Runs the client's handshake over `socket`, dialled as `host`, within
    /// the timeout.
    fn established(&self, mut socket: TcpStream, addr: SocketAddr, host: &str) -> io::Result<Core> {
        socket.set_nodelay(true)?;
        let name = server_name(host, self.by_roots)?;
        let handshake = TlsHandshake::client_named(Arc::clone(&self.config), name.clone())
            .map_err(|e| invalid(words(&e)))?;
        // Every read and write of the handshake waits at most what is left
        // of the timeout; the driver clears both timeouts as it returns.
        let until = Instant::now() + self.timeout;
        let established = coqui_peer::drive_stream_until(handshake, &mut socket, until)
            .map_err(|e| handshake_failed(e, |e| self.refusal(e, addr, &name)))?;
        check_alpn(&established.session)?;
        let core = Core::new(socket, Some(self.me.clone()));
        core.open(established.session, Some(&established.peer));
        Ok(core)
    }
}

impl Connect for TlsConnect {
    fn connect(&self) -> io::Result<Connection> {
        let (socket, addr) = dial(&self.address, self.timeout)?;
        self.handshake(socket, addr)
    }

    fn describe(&self) -> String {
        format!("tls {}", self.address)
    }
}

/// A TLS listener, at mutual TLS or server TLS as its configuration says.
/// It admits peers by the policy's access control list, every source when
/// there is none: by address as it accepts, reading nothing from a peer it
/// denies; at mutual TLS by fingerprint as the client presents its
/// certificate, in the handshake, which runs on the serving thread's first
/// read, so a client that connects and stalls holds only that thread.
pub struct TlsListen {
    listener: TcpListener,
    config: Arc<ServerConfig>,
    /// What decides a source by its address as it is accepted.
    admitting: Box<TlsConfig>,
}

impl core::fmt::Debug for TlsListen {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TlsListen")
            .field("addr", &self.listener.local_addr().ok())
            .field("acl", &self.admitting.policy.acl.is_some())
            .finish()
    }
}

impl TlsListen {
    /// Binds `address` (a wildcard included) as `config` says.
    pub fn bind(address: &str, config: &TlsConfig) -> io::Result<TlsListen> {
        TlsListen::from_listener(TcpListener::bind(bind_address(address)?)?, config)
    }

    /// A listener the caller bound itself, as `config` says.
    pub fn from_listener(listener: TcpListener, config: &TlsConfig) -> io::Result<TlsListen> {
        Ok(TlsListen {
            listener,
            config: config.server()?,
            admitting: Box::new(config.clone()),
        })
    }

    /// Where it listens.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// The next connection, before its handshake, or a peer the list
    /// denies by address, closed unread.
    pub fn accept(&self) -> io::Result<Accepted> {
        Ok(match self.accept_pending()? {
            Ok((core, pending, source)) => {
                Accepted::Connection(connection(core, Some(pending), format!("tls {source}"))?)
            }
            Err(source) => Accepted::Refused(source),
        })
    }

    /// The next connection with its handshake to come, or the address of
    /// a peer the list denies, closed unread.
    fn accept_pending(&self) -> io::Result<Result<(Core, Pending, SocketAddr), SocketAddr>> {
        let (socket, source) = self.listener.accept()?;
        let local = socket.local_addr()?;
        if self.admitting.admits(source, local).is_err() {
            let _ = socket.shutdown(Shutdown::Both);
            return Ok(Err(source));
        }
        socket.set_nodelay(true)?;
        let pending = Pending {
            config: Arc::clone(&self.config),
            source,
            local,
            mutual: self.admitting.is_mutual(),
        };
        Ok(Ok((Core::new(socket, None), pending, source)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    fn identity() -> Identity {
        Identity::generate().unwrap()
    }

    fn frame(body: &[u8]) -> Vec<u8> {
        let mut f = (body.len() as u32).to_le_bytes().to_vec();
        f.extend_from_slice(body);
        f
    }

    /// A listener and a client that pin each other, linked: the client's
    /// first frame has run the server's handshake on its first read.
    fn pair() -> (Connection, Connection) {
        let (server_id, client_id) = (identity(), identity());
        let server = TlsConfig::new(server_id.clone()).pins([client_id.fingerprint()]);
        let client = TlsConfig::new(client_id).pins([server_id.fingerprint()]);
        let listen = TlsListen::bind("127.0.0.1:0", &server).unwrap();
        let connect = TlsConnect::new(&listen.local_addr().unwrap().to_string(), &client).unwrap();
        let dialing = thread::spawn(move || {
            let mut c = connect.connect().unwrap();
            c.writer.write_frame(&frame(b"start")).unwrap();
            c
        });
        let Accepted::Connection(mut accepted) = listen.accept().unwrap() else {
            panic!("no access control list: every source proceeds");
        };
        let mut buf = Vec::new();
        assert!(accepted.reader.read_frame(&mut buf, 1 << 10).unwrap());
        assert_eq!(buf, b"start");
        (dialing.join().unwrap(), accepted)
    }

    #[test]
    fn frames_cross_both_ways_and_each_end_knows_the_other() {
        let (mut client, mut server) = pair();
        client.writer.write_frame(&frame(b"hello")).unwrap();
        let mut buf = Vec::new();
        assert!(server.reader.read_frame(&mut buf, 1 << 10).unwrap());
        assert_eq!(buf, b"hello");
        assert!(server.reader.peer_id().unwrap().starts_with("sha256:"));
        server
            .writer
            .write_frames(&[&frame(b"one"), &frame(b""), &frame(b"three")])
            .unwrap();
        for want in [&b"one"[..], b"", b"three"] {
            assert!(client.reader.read_frame(&mut buf, 1 << 10).unwrap());
            assert_eq!(buf, want);
        }
        assert_ne!(client.reader.peer_id(), server.reader.peer_id());
    }

    #[test]
    fn a_server_writes_nothing_before_its_handshake() {
        let id = identity();
        let config = TlsConfig::new(id.clone()).pins([id.fingerprint()]);
        let listen = TlsListen::bind("127.0.0.1:0", &config).unwrap();
        let _raw = TcpStream::connect(listen.local_addr().unwrap()).unwrap();
        let Accepted::Connection(mut server) = listen.accept().unwrap() else {
            panic!("every source proceeds");
        };
        let e = server.writer.write_frame(&frame(b"early")).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotConnected);
        assert_eq!(server.reader.peer_id(), None);
    }

    #[test]
    fn sixteen_mebibytes_cross_each_way_at_once() {
        let (client, server) = pair();
        let big: Vec<u8> = (0..16u32 << 20).map(|i| (i % 251) as u8).collect();
        let sent = frame(&big);
        let (mut cw, mut sw) = (client.writer, server.writer);
        let (mut cr, mut sr) = (client.reader, server.reader);
        let (s1, s2) = (sent.clone(), sent);
        let a = thread::spawn(move || cw.write_frame(&s1).unwrap());
        let b = thread::spawn(move || sw.write_frame(&s2).unwrap());
        let mut got = Vec::new();
        assert!(cr.read_frame(&mut got, 32 << 20).unwrap());
        assert!(got == big);
        assert!(sr.read_frame(&mut got, 32 << 20).unwrap());
        assert!(got == big);
        a.join().unwrap();
        b.join().unwrap();
    }

    #[test]
    fn an_identity_file_keeps_the_chain_after_its_certificate() {
        let dir = std::env::temp_dir().join(format!("guatiao-identity-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let leaf = identity();
        let issuer = identity();
        let issuer_pem = issuer.to_pem().unwrap();
        let issuer_cert = &issuer_pem[..issuer_pem.find("-----BEGIN PRIVATE KEY").unwrap()];
        let pem = leaf.to_pem().unwrap();
        let key_at = pem.find("-----BEGIN PRIVATE KEY").unwrap();
        let chained = format!("{}{issuer_cert}{}", &pem[..key_at], &pem[key_at..]);
        std::fs::write(dir.join(IDENTITY_FILE), chained).unwrap();
        let folder = storage::Folder::at(&dir);
        let read = Identity::open_or_create(&folder, IDENTITY_FILE).unwrap();
        assert_eq!(
            read.fingerprint(),
            leaf.fingerprint(),
            "the certificate's, not the chain's"
        );
        assert_eq!(read.intermediates_der().len(), 1);
        assert_eq!(
            Identity::read(&folder, IDENTITY_FILE)
                .unwrap()
                .unwrap()
                .fingerprint(),
            leaf.fingerprint(),
            "coqui-peer-tls's reader keeps the chain too"
        );
        assert_eq!(
            TlsConfig::open(folder).unwrap().fingerprint(),
            leaf.fingerprint()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_storage_keeps_the_identity_and_the_trust() {
        let records = storage::Memory::default();
        let made = TlsConfig::open(records.clone()).unwrap();
        let peer = identity();
        coqui_peer_tls::TrustStoreExt::accept_certificate(
            made.trust_store().unwrap(),
            peer.certificate_der(),
        )
        .unwrap();
        assert_eq!(records.list("accepted").unwrap().len(), 1);

        let again = TlsConfig::open(records).unwrap();
        assert_eq!(again.fingerprint(), made.fingerprint());
        let store = again.trust_store().unwrap();
        assert!(store.is_accepted(&peer.fingerprint()));
    }

    /// A storage whose every call fails.
    struct Locked;

    fn locked<T>() -> io::Result<T> {
        Err(io::Error::new(
            io::ErrorKind::ResourceBusy,
            "the key store is locked",
        ))
    }

    impl Storage for Locked {
        fn read(&self, _: &str) -> io::Result<Option<zeroize::Zeroizing<Vec<u8>>>> {
            locked()
        }
        fn create(&self, _: &str, _: &[u8], _: storage::Access) -> io::Result<bool> {
            locked()
        }
        fn replace(&self, _: &str, _: &[u8], _: storage::Access) -> io::Result<()> {
            locked()
        }
        fn take(&self, _: &str) -> io::Result<Option<zeroize::Zeroizing<Vec<u8>>>> {
            locked()
        }
        fn list(&self, _: &str) -> io::Result<Vec<String>> {
            locked()
        }
    }

    #[test]
    fn a_storages_error_reaches_the_caller_unchanged() {
        let error = TlsConfig::open(Locked).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::ResourceBusy);
        assert_eq!(error.to_string(), "the key store is locked");
    }

    #[test]
    fn an_end_with_close_notify_reads_as_a_clean_end() {
        let (mut client, mut server) = pair();
        let mut buf = Vec::new();
        server.writer.shutdown();
        assert!(!client.reader.read_frame(&mut buf, 1 << 10).unwrap());
    }

    #[test]
    fn a_listener_takes_a_list_naming_a_fingerprint_in_any_spelling_and_refuses_another_digest() {
        use coqui_net_acl::{Acl, Action, Rule};
        let id = identity();
        let listening = |fingerprint: String| {
            let mut rule = Rule::new(Action::Permit, "any".parse().unwrap());
            rule.fingerprint = Some(fingerprint);
            let mut policy = Policy::modern();
            policy.acl = Some(Acl {
                rules: vec![rule],
                default: Action::Deny,
            });
            let config = TlsConfig::new(id.clone())
                .pins([id.fingerprint()])
                .policy(policy);
            TlsListen::bind("127.0.0.1:0", &config)
        };
        listening(id.fingerprint().to_base32_grouped()).unwrap();
        assert!(listening("nonsense".into()).is_err());
        // Another digest could never match a peer known by SHA-256.
        let e = listening(format!("sha384:{}", "ab".repeat(48))).unwrap_err();
        assert!(e.to_string().contains("SHA-256"), "{e}");
    }

    #[test]
    fn every_refusal_has_its_own_words() {
        let cases = [
            (Refusal::NotPinned, "is not pinned"),
            (Refusal::NotAccepted, "is not accepted"),
            (Refusal::NotTrusted, "is not trusted"),
            (Refusal::ChainWhenPinned, "presented a certificate chain"),
            (Refusal::NameMismatch, "not for the name dialled"),
            (
                Refusal::PeerDenied { rule: Some(1) },
                "the access control list denies the client (rule 20)",
            ),
            (
                Refusal::PeerDenied { rule: None },
                "the access control list denies the client (its default)",
            ),
            (
                Refusal::AddressDenied { rule: Some(0) },
                "the access control list denies the client by its address (rule 10)",
            ),
            (
                Refusal::AddressUnknown,
                "an address this connection does not tell",
            ),
        ];
        let mut said = alloc::collections::BTreeSet::new();
        for (refusal, want) in cases {
            let why = refused(refusal, "the client");
            assert!(why.contains(want), "{refusal:?}: {why}");
            assert!(said.insert(why), "{refusal:?} shares its words");
        }
        let e = untrusted_by_server(Some(Refusal::NotAccepted), "");
        assert!(e.to_string().contains("waits there"), "{e}");
        let e = address_refused("the server at 192.0.2.1:7443");
        assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
        assert!(e.to_string().contains("access_denied"), "{e}");
    }

    #[test]
    fn an_end_without_close_notify_is_an_error_not_an_end() {
        let (mut client, mut server) = pair();
        server.writer.write_frame(&frame(b"heard")).unwrap();
        let mut buf = Vec::new();
        assert!(client.reader.read_frame(&mut buf, 1 << 10).unwrap());
        // The socket alone ends: a truncation, which reads as one.
        (server.closer.take().unwrap())();
        let e = client.reader.read_frame(&mut buf, 1 << 10).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::UnexpectedEof, "{e}");
    }

    #[test]
    fn a_handshake_has_one_deadline_however_slowly_the_peer_sends() {
        let id = identity();
        let config = TlsConfig::new(id.clone()).pins([id.fingerprint()]);
        let listen = TlsListen::bind("127.0.0.1:0", &config).unwrap();
        let mut raw = TcpStream::connect(listen.local_addr().unwrap()).unwrap();
        let Accepted::Connection(mut server) = listen.accept().unwrap() else {
            panic!("every source proceeds");
        };
        // A byte each 100 ms, each read well within its 300 ms bound.
        let trickle = thread::spawn(move || {
            let hello = [0x16u8, 3, 1, 0x40, 0];
            for b in hello.iter().cycle().take(100) {
                if raw.write_all(&[*b]).is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        });
        server
            .reader
            .set_timeout(Some(Duration::from_millis(300)))
            .unwrap();
        let started = Instant::now();
        let mut buf = Vec::new();
        assert!(server.reader.read_frame(&mut buf, 1 << 10).is_err());
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
        drop(server);
        trickle.join().unwrap();
    }
}

#[cfg(test)]
mod bare_tests {
    use super::bare;

    #[test]
    fn a_shown_setting_loses_its_type_names() {
        assert_eq!(bare("bool(true)"), "true");
        assert_eq!(bare("unset"), "unset");
        assert_eq!(bare("[TlsVersion(1.2), TlsVersion(1.3)]"), "[1.2, 1.3]");
        assert_eq!(bare("Duration(60s)"), "60s");
    }
}
