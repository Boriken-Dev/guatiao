// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The secure level: mutual TLS between a host and a server, in this
//! process and across two; pinning, pairing through a trust store, the
//! access control list by address and by fingerprint, a removed peer, and
//! large calls beside small ones.

#![cfg(feature = "tls")]

mod common;

use alloc::sync::Arc;
use core::time::Duration;
use std::io::Read;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Instant;

extern crate alloc;

use common::procs;
use greeter_kind::{Counter, Greeter};
use guatiao::library::Registry;
use guatiao::value::convert::TryAsRef;
use guatiao_source_remote::acl::{Acl, Action, Rule};
use guatiao_source_remote::transport::Connect;
use guatiao_source_remote::transport::tcp::Accepted;
use guatiao_source_remote::transport::tls::storage::Folder;
use guatiao_source_remote::transport::tls::{
    Identity, PeerId, Policy, TlsConfig, TlsConnect, TlsListen, TrustStore,
};
use guatiao_source_remote::{Link, LinkOptions, RemoteSource, Server, Trust};

/// A directory of its own under the target's scratch space, emptied.
fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("secure_tls")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Links a server set up, kept for the test to look at.
type Served = Arc<Mutex<Vec<Arc<Link>>>>;

/// A secure server of the test greeter on loopback, serving every link
/// it accepts; answers its address and the links it set up.
fn serve(config: &TlsConfig, server: Server) -> (String, Served) {
    let listener = TlsListen::bind("127.0.0.1:0", config).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let served = Served::default();
    let keep = Arc::clone(&served);
    std::thread::spawn(move || {
        while let Ok(accepted) = listener.accept() {
            if let Accepted::Connection(conn) = accepted {
                let server = server.clone();
                let keep = Arc::clone(&keep);
                std::thread::spawn(move || {
                    if let Ok(link) = server.serve(conn) {
                        keep.lock().unwrap().push(link);
                    }
                });
            }
        }
    });
    (address, served)
}

fn listen(config: &TlsConfig, server: Server) -> String {
    serve(config, server).0
}

fn secure_server() -> Server {
    common::server(LinkOptions::new(Trust::Secure))
}

fn source(address: &str, config: &TlsConfig) -> RemoteSource {
    RemoteSource::new(
        Box::new(TlsConnect::new(address, config).unwrap()),
        LinkOptions::new(Trust::Secure),
    )
}

/// Refreshes a registry over `source`: the registry and what was refused.
fn refresh(source: &RemoteSource) -> (Registry, Vec<String>) {
    let mut registry = Registry::new("host", "1.0");
    registry.add_source("remote", source.clone()).unwrap();
    let refreshed = registry.refresh();
    let refused = refreshed.refused.iter().map(|r| r.reason.clone()).collect();
    (registry, refused)
}

fn greeting(registry: &Registry) -> String {
    let greeter = registry
        .offers::<dyn Greeter>()
        .next()
        .expect("a greeter")
        .shared()
        .unwrap();
    let map = greeter.greet("tls").unwrap();
    map.get("greeting")
        .and_then(TryAsRef::<str>::try_as_ref)
        .unwrap_or_default()
        .to_string()
}

#[test]
fn pinned_ends_link_and_each_knows_the_other_by_fingerprint() {
    let (server_id, client_id) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let server = TlsConfig::new(server_id.clone()).pins([client_id.fingerprint()]);
    let client = TlsConfig::new(client_id.clone()).pins([server_id.fingerprint()]);
    let (address, served) = serve(&server, secure_server());
    let source = source(&address, &client);
    let (registry, refused) = refresh(&source);
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(greeting(&registry), "hello, tls");
    let link = source.link().unwrap();
    assert_eq!(link.trust(), Trust::Secure);
    assert_eq!(
        link.peer_id(),
        Some(server_id.fingerprint().canonical().as_str())
    );
    let held = served.lock().unwrap();
    assert_eq!(held.len(), 1);
    assert_eq!(
        held[0].peer_id(),
        Some(client_id.fingerprint().canonical().as_str())
    );
    assert!(
        held[0].peer().starts_with("tls 127.0.0.1:"),
        "{}",
        held[0].peer()
    );
}

#[test]
fn a_server_matching_no_pin_is_refused_by_the_client() {
    let (server_id, client_id) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let stranger = Identity::generate().unwrap().fingerprint();
    let server = TlsConfig::new(server_id).pins([client_id.fingerprint()]);
    let client = TlsConfig::new(client_id).pins([stranger]);
    let address = listen(&server, secure_server());
    let e = TlsConnect::new(&address, &client)
        .unwrap()
        .connect()
        .unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied, "{e}");
    assert!(
        e.to_string().contains("is not one this client trusts"),
        "{e}"
    );
}

#[test]
fn a_client_the_store_does_not_know_waits_with_its_address_until_accepted() {
    let dir = scratch("store");
    let server = TlsConfig::open(Folder::at(&dir)).unwrap();
    let client_id = Identity::generate().unwrap();
    let client = TlsConfig::new(client_id.clone()).pins([server.fingerprint()]);
    let address = listen(&server, secure_server());

    let source = source(&address, &client);
    let (_, refused) = refresh(&source);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("does not trust this client"),
        "{refused:?}"
    );
    assert!(
        refused[0].contains(&client_id.fingerprint().canonical()),
        "{refused:?}"
    );

    let store = TrustStore::open(Folder::at(&dir));
    common::eventually("the client waits", || !store.waiting().unwrap().is_empty());
    let waiting = store.waiting().unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].id, client_id.fingerprint());
    let from = waiting[0].source.expect("the address it came from");
    assert!(from.ip().is_loopback(), "{from}");

    store.accept(&client_id.fingerprint()).unwrap();
    source.disconnect();
    let (registry, refused) = refresh(&source);
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(greeting(&registry), "hello, tls");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A rustls client presenting `victim`'s certificate, signing with a key
/// that is not its own.
fn impostor(victim: &Identity) -> Arc<rustls::ClientConfig> {
    use rustls::client::ResolvesClientCert;
    use rustls::pki_types::CertificateDer;
    use rustls::sign::CertifiedKey;

    #[derive(Debug)]
    struct Impostor(Arc<CertifiedKey>);
    impl ResolvesClientCert for Impostor {
        fn resolve(&self, _: &[&[u8]], _: &[rustls::SignatureScheme]) -> Option<Arc<CertifiedKey>> {
            Some(Arc::clone(&self.0))
        }
        fn has_certs(&self) -> bool {
            true
        }
    }
    let key = Identity::generate().unwrap().private_key_der();
    let signing = rustls::crypto::ring::sign::any_supported_type(&key).unwrap();
    let certificate = CertificateDer::from(victim.certificate_der().to_vec());
    let verifier = coqui_peer_tls::PeerServerVerifier::new(
        &coqui_peer_tls::Trust::AnyWithKeyProof,
        &Policy::default(),
    )
    .unwrap();
    let mut config = rustls::ClientConfig::builder_with_provider(coqui_peer_tls::crypto_provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_cert_resolver(Arc::new(Impostor(Arc::new(CertifiedKey::new(
            vec![certificate],
            signing,
        )))));
    config.alpn_protocols = vec![b"guatiao-remote".to_vec()];
    Arc::new(config)
}

#[test]
fn a_stolen_certificate_without_its_key_leaves_no_waiting_entry() {
    let dir = scratch("stolen");
    let server = TlsConfig::open(Folder::at(&dir)).unwrap();
    let address = listen(&server, secure_server());
    let victim = Identity::generate().unwrap();

    let handshake = coqui_peer_tls::TlsHandshake::client(impostor(&victim)).unwrap();
    let mut socket = TcpStream::connect(&address).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    // TLS 1.3 lets the client finish; the server refuses at its signature.
    if coqui_peer::drive_stream(handshake, &mut socket).is_ok() {
        let mut byte = [0u8; 1];
        let _ = socket.read(&mut byte);
    }
    // A genuine stranger, for contrast, is recorded.
    let genuine = TlsConfig::new(Identity::generate().unwrap()).pins([server.fingerprint()]);
    let _ = refresh(&source(&address, &genuine));
    let store = TrustStore::open(Folder::at(&dir));
    common::eventually("the genuine client waits", || {
        !store.waiting().unwrap().is_empty()
    });
    let waiting: Vec<PeerId> = store.waiting().unwrap().into_iter().map(|w| w.id).collect();
    assert_eq!(waiting, [genuine.fingerprint()]);
    assert!(!waiting.contains(&victim.fingerprint()));
    let _ = std::fs::remove_dir_all(&dir);
}

fn acl(rules: Vec<Rule>) -> Acl {
    Acl {
        rules,
        default: Action::Deny,
    }
}

#[test]
fn the_access_control_list_closes_a_denied_source_before_the_handshake() {
    let (server_id, client_id) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let mut policy = Policy::modern();
    policy.acl = Some(acl(vec![Rule::new(
        Action::Permit,
        "10.0.0.0/8".parse().unwrap(),
    )]));
    let server = TlsConfig::new(server_id.clone())
        .pins([client_id.fingerprint()])
        .policy(policy);
    let listener = TlsListen::bind("127.0.0.1:0", &server).unwrap();
    let mut raw = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    assert!(matches!(listener.accept().unwrap(), Accepted::Refused(_)));
    raw.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut byte = [0u8; 1];
    assert!(
        matches!(raw.read(&mut byte), Ok(0) | Err(_)),
        "nothing is sent to it"
    );

    // The same client through the front door is refused the same way.
    let client = TlsConfig::new(client_id).pins([server_id.fingerprint()]);
    let connect = TlsConnect::new(&listener.local_addr().unwrap().to_string(), &client).unwrap();
    let dialing = std::thread::spawn(move || connect.connect());
    assert!(matches!(listener.accept().unwrap(), Accepted::Refused(_)));
    assert!(dialing.join().unwrap().is_err());
}

#[test]
fn ending_the_links_ends_one_still_in_its_tls_handshake() {
    let server_id = Identity::generate().unwrap();
    let config = TlsConfig::new(server_id).pins([Identity::generate().unwrap().fingerprint()]);
    let listener = TlsListen::bind("127.0.0.1:0", &config).unwrap();
    // Connected, and never sends its ClientHello: the TLS handshake would
    // wait out the link's 10 s bound.
    let _silent = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let Accepted::Connection(conn) = listener.accept().unwrap() else {
        panic!("a permitted source");
    };
    let took = common::ended_in_handshake(&secure_server(), conn);
    assert!(took < Duration::from_secs(3), "{took:?}");
}

#[test]
fn a_fingerprint_rule_refuses_a_trusted_peer_once_the_handshake_names_it() {
    let (server_id, allowed, denied) = (
        Identity::generate().unwrap(),
        Identity::generate().unwrap(),
        Identity::generate().unwrap(),
    );
    let mut deny = Rule::new(Action::Deny, "any".parse().unwrap());
    // Any spelling of a fingerprint names it.
    deny.fingerprint = Some(denied.fingerprint().to_base32_grouped());
    let mut policy = Policy::modern();
    policy.acl = Some(acl(vec![
        deny,
        Rule::new(Action::Permit, "127.0.0.0/8".parse().unwrap()),
    ]));
    let server = TlsConfig::new(server_id.clone())
        .pins([allowed.fingerprint(), denied.fingerprint()])
        .policy(policy);
    let address = listen(&server, secure_server());

    let ok = TlsConfig::new(allowed).pins([server_id.fingerprint()]);
    let (registry, refused) = refresh(&source(&address, &ok));
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(greeting(&registry), "hello, tls");

    let no = TlsConfig::new(denied).pins([server_id.fingerprint()]);
    let (registry, refused) = refresh(&source(&address, &no));
    assert_eq!(registry.offers::<dyn Greeter>().count(), 0);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0].contains("access control list refuses it"),
        "{refused:?}"
    );
}

#[test]
fn a_list_permitting_one_fingerprint_admits_it_alone() {
    let (server_id, one, other) = (
        Identity::generate().unwrap(),
        Identity::generate().unwrap(),
        Identity::generate().unwrap(),
    );
    // Deferred for every address, then decided by the fingerprint.
    let mut only = Rule::new(Action::Permit, "any".parse().unwrap());
    only.fingerprint = Some(one.fingerprint().canonical());
    let mut policy = Policy::modern();
    policy.acl = Some(acl(vec![only]));
    let server = TlsConfig::new(server_id.clone())
        .pins([one.fingerprint(), other.fingerprint()])
        .policy(policy);
    let address = listen(&server, secure_server());
    let yes = TlsConfig::new(one).pins([server_id.fingerprint()]);
    let (registry, refused) = refresh(&source(&address, &yes));
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(greeting(&registry), "hello, tls");
    let no = TlsConfig::new(other).pins([server_id.fingerprint()]);
    let (registry, refused) = refresh(&source(&address, &no));
    assert_eq!(registry.offers::<dyn Greeter>().count(), 0, "{refused:?}");
}

/// A store keeps waiting only a stranger its access control list could
/// admit: one whose fingerprint no rule permits from its address is
/// refused as it presents its certificate, so no operator is offered it.
#[test]
fn a_stranger_the_list_will_never_admit_is_not_kept_waiting() {
    let dir = scratch("never_admitted");
    let (admitted, never) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    // Every source is deferred to the fingerprint rule.
    let mut only = Rule::new(Action::Permit, "any".parse().unwrap());
    only.fingerprint = Some(admitted.fingerprint().canonical());
    let mut policy = Policy::modern();
    policy.acl = Some(acl(vec![only]));
    let server = TlsConfig::open(Folder::at(&dir)).unwrap().policy(policy);
    let address = listen(&server, secure_server());

    let no = TlsConfig::new(never).pins([server.fingerprint()]);
    let (_, refused) = refresh(&source(&address, &no));
    assert_eq!(refused.len(), 1, "{refused:?}");
    // The stranger the list names waits for an operator to accept it.
    let yes = TlsConfig::new(admitted.clone()).pins([server.fingerprint()]);
    let (_, refused) = refresh(&source(&address, &yes));
    assert_eq!(refused.len(), 1, "{refused:?}");
    let store = TrustStore::open(Folder::at(&dir));
    common::eventually("the stranger the list names waits", || {
        !store.waiting().unwrap().is_empty()
    });
    let waiting: Vec<PeerId> = store.waiting().unwrap().into_iter().map(|w| w.id).collect();
    assert_eq!(waiting, [admitted.fingerprint()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_client_has_no_access_control_list() {
    let id = Identity::generate().unwrap();
    let mut policy = Policy::modern();
    policy.acl = Some(acl(Vec::new()));
    let client = TlsConfig::new(id.clone())
        .pins([id.fingerprint()])
        .policy(policy);
    let e = TlsConnect::new("127.0.0.1:9", &client).unwrap_err();
    assert!(e.to_string().contains("a client has none"), "{e}");
}

/// A TLS server that pins the client but names no application protocol
/// is not a guatiao server.
#[test]
fn a_server_agreeing_no_application_protocol_is_refused() {
    let (server_id, client_id) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let trust =
        coqui_peer_tls::Trust::Pinned(coqui_peer_tls::Pins::fixed([client_id.fingerprint()]));
    let config = Arc::new(
        coqui_peer_tls::ServerBuilder::new()
            .identity(&server_id)
            .client_auth(coqui_peer_tls::ClientAuth::Required(trust))
            .build()
            .unwrap()
            .config,
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let serving = std::thread::spawn(move || {
        let (socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let _ = coqui_peer_tls::accept(config, socket);
    });
    let client = TlsConfig::new(client_id).pins([server_id.fingerprint()]);
    let e = TlsConnect::new(&address, &client)
        .unwrap()
        .connect()
        .unwrap_err();
    assert!(e.to_string().contains("application protocol"), "{e}");
    serving.join().unwrap();
}

#[test]
fn a_peer_removed_from_the_store_cannot_link_again() {
    let dir = scratch("removed");
    let server = TlsConfig::open(Folder::at(&dir)).unwrap();
    let client_id = Identity::generate().unwrap();
    let store = TrustStore::open(Folder::at(&dir));
    coqui_peer_tls::TrustStoreExt::accept_certificate(&store, client_id.certificate_der()).unwrap();
    let address = listen(&server, secure_server());
    let client = TlsConfig::new(client_id.clone()).pins([server.fingerprint()]);
    // One connector for both links: a TLS session it kept could resume.
    let source = source(&address, &client);
    let (registry, refused) = refresh(&source);
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(greeting(&registry), "hello, tls");
    drop(registry);
    source.disconnect();

    assert_eq!(
        store.remove(&client_id.fingerprint()).unwrap(),
        [client_id.fingerprint()]
    );
    let (registry, refused) = refresh(&source);
    assert_eq!(registry.offers::<dyn Greeter>().count(), 0, "{refused:?}");
    assert!(
        refused
            .iter()
            .any(|r| r.contains("does not trust this client")),
        "{refused:?}"
    );
    // A refusal is a trust failure, not a peer gone.
    let e = source.link().unwrap_err();
    assert_eq!(e.status, guatiao::Status::GUATIAO_ERR_BAD_VALUE, "{e:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The control for the test above: resumption kept by the policy (listed
/// among the differences from modern) lets a removed peer back in on the
/// session it holds.
#[test]
fn resumption_kept_by_the_policy_lets_a_removed_peer_link_again() {
    let dir = scratch("resumed");
    let mut policy = Policy::modern();
    policy.allow_resumption = true;
    let server = TlsConfig::open(Folder::at(&dir))
        .unwrap()
        .policy(policy.clone());
    assert!(
        server
            .tls_differences()
            .iter()
            .any(|w| w.setting == "allow_resumption"),
        "{:?}",
        server.tls_differences()
    );
    let client_id = Identity::generate().unwrap();
    let store = TrustStore::open(Folder::at(&dir));
    coqui_peer_tls::TrustStoreExt::accept_certificate(&store, client_id.certificate_der()).unwrap();
    let address = listen(&server, secure_server());
    let client = TlsConfig::new(client_id.clone())
        .pins([server.fingerprint()])
        .policy(policy);
    let source = source(&address, &client);
    let (registry, refused) = refresh(&source);
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(greeting(&registry), "hello, tls");
    drop(registry);
    source.disconnect();

    assert_eq!(
        store.remove(&client_id.fingerprint()).unwrap(),
        [client_id.fingerprint()]
    );
    let (registry, refused) = refresh(&source);
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(greeting(&registry), "hello, tls");
    drop(registry);
    source.disconnect();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A certificate and its key as rustls takes them.
fn certified(
    id: &Identity,
) -> (
    rustls::pki_types::CertificateDer<'static>,
    rustls::pki_types::PrivateKeyDer<'static>,
) {
    (
        rustls::pki_types::CertificateDer::from(id.certificate_der().to_vec()),
        id.private_key_der(),
    )
}

/// A TLS server presenting `id`'s certificate with a chain behind it,
/// accepting any client that proves its key.
fn chain_server(id: &Identity) -> String {
    let (certificate, key) = certified(id);
    let extra = certified(&Identity::generate().unwrap()).0;
    let verifier =
        coqui_peer_tls::PeerClientVerifier::builder(&coqui_peer_tls::Trust::AnyWithKeyProof)
            .build()
            .unwrap();
    let mut config = rustls::ServerConfig::builder_with_provider(coqui_peer_tls::crypto_provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_client_cert_verifier(verifier)
        .with_single_cert(vec![certificate, extra], key)
        .unwrap();
    config.alpn_protocols = vec![b"guatiao-remote".to_vec()];
    let config = Arc::new(config);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let (socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let _ = coqui_peer_tls::accept(config, socket);
    });
    address
}

/// What `client` is told connecting to `address`: the status and the words.
fn refused_link(address: &str, client: &TlsConfig) -> (guatiao::Status, String) {
    let e = source(address, client).link().unwrap_err();
    (e.status, e.message().to_string())
}

#[test]
fn a_client_says_why_it_refuses_a_server() {
    let server_id = Identity::generate().unwrap();
    let client_id = Identity::generate().unwrap();
    let server = TlsConfig::new(server_id.clone()).pins([client_id.fingerprint()]);
    let address = listen(&server, secure_server());

    // Pinning another server.
    let stranger = Identity::generate().unwrap().fingerprint();
    let pinned = TlsConfig::new(client_id.clone()).pins([stranger]);
    let (status, why) = refused_link(&address, &pinned);
    assert_eq!(status, guatiao::Status::GUATIAO_ERR_BAD_VALUE, "{why}");
    assert!(why.contains("is not one this client trusts"), "{why}");
    assert!(why.contains("is not pinned"), "{why}");

    // Trusting what its store accepted, which this server is not.
    let dir = scratch("client_store");
    let stored = TlsConfig::open(Folder::at(&dir)).unwrap();
    let server = TlsConfig::new(server_id.clone()).pins([stored.fingerprint()]);
    let address = listen(&server, secure_server());
    let (status, why) = refused_link(&address, &stored);
    assert_eq!(status, guatiao::Status::GUATIAO_ERR_BAD_VALUE, "{why}");
    assert!(why.contains("is not accepted"), "{why}");

    // A pinned server presenting a chain.
    let address = chain_server(&server_id);
    let client = TlsConfig::new(client_id).pins([server_id.fingerprint()]);
    let (status, why) = refused_link(&address, &client);
    assert_eq!(status, guatiao::Status::GUATIAO_ERR_BAD_VALUE, "{why}");
    assert!(why.contains("presented a certificate chain"), "{why}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A listener serving one link: its address, and what serving it answered.
fn serve_once(config: &TlsConfig) -> (String, std::thread::JoinHandle<String>) {
    let listener = TlsListen::bind("127.0.0.1:0", config).unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let serving = std::thread::spawn(move || {
        let Accepted::Connection(conn) = listener.accept().unwrap() else {
            panic!("no access control list: every source proceeds");
        };
        match secure_server().serve(conn) {
            Ok(_) => "served".to_string(),
            Err(e) => e.to_string(),
        }
    });
    (address, serving)
}

/// A rustls client presenting `id`'s certificate with a chain behind it.
fn chain_client(id: &Identity) -> Arc<rustls::ClientConfig> {
    let (certificate, key) = certified(id);
    let extra = certified(&Identity::generate().unwrap()).0;
    let verifier = coqui_peer_tls::PeerServerVerifier::new(
        &coqui_peer_tls::Trust::AnyWithKeyProof,
        &Policy::default(),
    )
    .unwrap();
    let mut config = rustls::ClientConfig::builder_with_provider(coqui_peer_tls::crypto_provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_auth_cert(vec![certificate, extra], key)
        .unwrap();
    config.alpn_protocols = vec![b"guatiao-remote".to_vec()];
    Arc::new(config)
}

#[test]
fn a_server_says_why_it_refuses_a_client() {
    let server_id = Identity::generate().unwrap();
    let (known, stranger) = (Identity::generate().unwrap(), Identity::generate().unwrap());

    // Pinning another client.
    let server = TlsConfig::new(server_id.clone()).pins([known.fingerprint()]);
    let (address, serving) = serve_once(&server);
    let client = TlsConfig::new(stranger.clone()).pins([server_id.fingerprint()]);
    let _ = refresh(&source(&address, &client));
    let why = serving.join().unwrap();
    assert!(why.contains("the client is not pinned"), "{why}");

    // A store that has not accepted it: it waits there.
    let dir = scratch("server_refuses");
    let server = TlsConfig::open(Folder::at(&dir)).unwrap();
    let (address, serving) = serve_once(&server);
    let client = TlsConfig::new(stranger.clone()).pins([server.fingerprint()]);
    let _ = refresh(&source(&address, &client));
    let why = serving.join().unwrap();
    assert!(why.contains("the client is not accepted"), "{why}");
    assert!(why.contains("waits there"), "{why}");

    // A pinned client presenting a chain.
    let server = TlsConfig::new(server_id).pins([known.fingerprint()]);
    let (address, serving) = serve_once(&server);
    let handshake = coqui_peer_tls::TlsHandshake::client(chain_client(&known)).unwrap();
    let mut socket = TcpStream::connect(&address).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let _ = coqui_peer::drive_stream(handshake, &mut socket);
    let why = serving.join().unwrap();
    assert!(why.contains("presented a certificate chain"), "{why}");
    drop(socket);

    // A list refusing it by its fingerprint, from any address.
    let mut deny = Rule::new(Action::Deny, "any".parse().unwrap());
    deny.fingerprint = Some(stranger.fingerprint().canonical());
    let mut policy = Policy::modern();
    policy.acl = Some(Acl {
        rules: vec![deny],
        default: Action::Permit,
    });
    let server = TlsConfig::new(Identity::generate().unwrap())
        .pins([stranger.fingerprint()])
        .policy(policy);
    let (address, serving) = serve_once(&server);
    let client = TlsConfig::new(stranger).pins([server.fingerprint()]);
    let _ = refresh(&source(&address, &client));
    let why = serving.join().unwrap();
    assert!(
        why.contains("the access control list denies the client (rule 10)"),
        "{why}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A listener whose store decides and whose list names a fingerprint
/// verifies its client through a configuration made for the connection:
/// that configuration is held to the policy as the listener's own is, so
/// a policy allowing TLS 1.2 takes a client offering it alone.
#[test]
fn a_policy_allowing_tls_1_2_holds_for_a_connection_the_list_defers() {
    let dir = scratch("tls12");
    let client_id = Identity::generate().unwrap();
    let mut named = Rule::new(Action::Permit, "any".parse().unwrap());
    named.fingerprint = Some(client_id.fingerprint().canonical());
    let mut policy = Policy::intermediate();
    policy.acl = Some(acl(vec![named]));
    let server = TlsConfig::open(Folder::at(&dir)).unwrap().policy(policy);
    coqui_peer_tls::TrustStoreExt::accept_certificate(
        server.trust_store().unwrap(),
        client_id.certificate_der(),
    )
    .unwrap();
    let address = listen(&server, secure_server());
    let mut only_1_2 = Policy::intermediate();
    only_1_2.tls_versions = vec![coqui_peer_tls::TlsVersion::V1_2];
    let client = TlsConfig::new(client_id)
        .pins([server.fingerprint()])
        .policy(only_1_2);
    let (registry, refused) = refresh(&source(&address, &client));
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(greeting(&registry), "hello, tls");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A server of coqui-peer-tls's own whose list refuses this client's
/// address at its hello answers `access_denied`: the client says the
/// server's list refuses its address.
#[test]
fn a_client_refused_by_address_at_its_hello_says_so() {
    let (server_id, client_id) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let mut policy = Policy::modern();
    policy.acl = Some(acl(vec![Rule::new(
        Action::Permit,
        "10.0.0.0/8".parse().unwrap(),
    )]));
    let trust =
        coqui_peer_tls::Trust::Pinned(coqui_peer_tls::Pins::fixed([client_id.fingerprint()]));
    let config = Arc::new(
        coqui_peer_tls::ServerBuilder::new()
            .identity(&server_id)
            .client_auth(coqui_peer_tls::ClientAuth::Required(trust))
            .alpn([coqui_peer_tls::Alpn::try_from("guatiao-remote").unwrap()])
            .policy(policy)
            .build()
            .unwrap()
            .config,
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let (socket, _) = listener.accept().unwrap();
        let _ = coqui_peer_tls::accept(config, socket);
    });
    let client = TlsConfig::new(client_id).pins([server_id.fingerprint()]);
    let e = TlsConnect::new(&address, &client)
        .unwrap()
        .connect()
        .unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied, "{e}");
    assert!(e.to_string().contains("access_denied"), "{e}");
    assert!(
        e.to_string()
            .contains("its access control list does not admit this client's address"),
        "{e}"
    );
}

/// The alert a refusing server sends is `certificate_unknown`, and the
/// client says so: heard before it wrote anything, nothing races it.
#[test]
fn a_refused_client_hears_its_certificate_was_refused() {
    let dir = scratch("alert");
    let server = TlsConfig::open(Folder::at(&dir)).unwrap();
    let address = listen(&server, secure_server());
    let client_id = Identity::generate().unwrap();
    let client = TlsConfig::new(client_id.clone()).pins([server.fingerprint()]);
    let mut conn = TlsConnect::new(&address, &client)
        .unwrap()
        .connect()
        .unwrap();
    conn.reader
        .set_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = Vec::new();
    let e = conn.reader.read_frame(&mut buf, 1 << 10).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied, "{e}");
    let why = e.to_string();
    assert!(why.contains("certificate_unknown"), "{why}");
    assert!(why.contains("does not trust this client"), "{why}");
    assert!(why.contains(&client_id.fingerprint().canonical()), "{why}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A secure link and a trusted one to the same greeter, for comparing.
fn linked_pair() -> (RemoteSource, Registry) {
    let (server_id, client_id) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let server = TlsConfig::new(server_id.clone()).pins([client_id.fingerprint()]);
    let client = TlsConfig::new(client_id).pins([server_id.fingerprint()]);
    let address = listen(&server, secure_server());
    let source = source(&address, &client);
    let (registry, refused) = refresh(&source);
    assert!(refused.is_empty(), "{refused:?}");
    (source, registry)
}

#[test]
fn arguments_far_past_a_record_cross_both_ways_at_once() {
    let (_source, registry) = linked_pair();
    let greeter = registry
        .offers::<dyn Greeter>()
        .next()
        .unwrap()
        .shared()
        .unwrap();
    let name = "x".repeat(8 << 20);
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let greeter = greeter.clone();
            let name = name.clone();
            std::thread::spawn(move || greeter.greet(&name).unwrap())
        })
        .collect();
    for t in threads {
        let map = t.join().unwrap();
        let said = map
            .get("greeting")
            .and_then(TryAsRef::<str>::try_as_ref)
            .unwrap();
        assert_eq!(said.len(), "hello, ".len() + (8 << 20));
    }
}

fn median(v: &mut [Duration]) -> Duration {
    v.sort();
    v[v.len() / 2]
}

/// The reader thread is never held up by a writer: small calls while
/// large ones stream wait less than a large call takes, at most behind a
/// frame already on the connection; a reader starved by a lock held across
/// a read waits whole transfers. Both are timed in the same run, so a
/// loaded machine slows them together.
#[test]
fn small_calls_stay_quick_while_large_ones_stream() {
    let (_source, registry) = linked_pair();
    let greeter = registry
        .offers::<dyn Greeter>()
        .next()
        .unwrap()
        .shared()
        .unwrap();
    let counter = registry
        .offers::<dyn Counter>()
        .next()
        .unwrap()
        .shared()
        .unwrap();
    for _ in 0..50 {
        counter.count();
    }
    let mut idle: Vec<Duration> = (0..200)
        .map(|_| {
            let t = Instant::now();
            counter.count();
            t.elapsed()
        })
        .collect();
    let stop = Arc::new(core::sync::atomic::AtomicBool::new(false));
    let streaming: Vec<_> = (0..2)
        .map(|_| {
            let greeter = greeter.clone();
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                let name = "y".repeat(4 << 20);
                let mut took = Vec::new();
                while !stop.load(core::sync::atomic::Ordering::Relaxed) {
                    let t = Instant::now();
                    greeter.greet(&name).unwrap();
                    took.push(t.elapsed());
                }
                took
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(100));
    let mut busy: Vec<Duration> = (0..200)
        .map(|_| {
            let t = Instant::now();
            counter.count();
            t.elapsed()
        })
        .collect();
    stop.store(true, core::sync::atomic::Ordering::Relaxed);
    let mut large: Vec<Duration> = streaming
        .into_iter()
        .flat_map(|t| t.join().unwrap())
        .collect();
    assert!(!large.is_empty());
    let n = large.len();
    let (idle, busy, large) = (median(&mut idle), median(&mut busy), median(&mut large));
    println!(
        "small call p50: {idle:?} alone, {busy:?} beside {n} calls of 4 MiB taking {large:?} each"
    );
    assert!(
        busy < large,
        "small calls waited {busy:?} beside large ones taking {large:?} ({idle:?} alone)"
    );
}

fn server_program() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_guatiao-remote-server"))
}

fn kinds_json() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/greeter_kind/include/greeter_kind.kinds.json")
}

/// The server is a host too: what a source it adds says, it prints, as it
/// prints what a refresh refused. Here the remote source file itself, its
/// policy keeping resumption.
#[test]
fn the_server_prints_what_a_source_it_adds_says() {
    let Some(remote) = procs::library("guatiao_source_remote") else {
        panic!("guatiao_source_remote is not built beside the server");
    };
    let dir = scratch("server_notes");
    std::fs::write(dir.join("link.key"), "a key").unwrap();
    let config = format!(
        "{}={{\"connect\": \"tls://127.0.0.1:9\", \"security\": \"server-tls\", \
         \"pins\": [\"sha256:{}\"], \"policy\": {{\"allow_resumption\": true}}}}",
        remote.display(),
        "0".repeat(64)
    );
    let (mut child, lines) = procs::start(
        Command::new(server_program())
            .args(["--listen", "tcp://127.0.0.1:0", "--security", "none"])
            .args(["--range", "127.0.0.1", "--key-file"])
            .arg(dir.join("link.key"))
            .arg("--source")
            .arg(config),
    );
    let mut said = String::new();
    let until = Instant::now() + procs::DEADLINE;
    while !said.contains("serving tcp://") && Instant::now() < until {
        match lines.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => {
                said.push_str(&line);
                said.push('\n');
            }
            Err(_) if child.try_wait().unwrap().is_some() => break,
            Err(_) => {}
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    assert!(
        said.contains(&format!(
            "{}: differs from the modern profile: allow_resumption = true (modern: false)",
            remote.display()
        )),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a source says first on a later refresh is printed too: a peer
/// manifest with a policy that differs from modern, written once the server runs, is read by
/// its `--refresh-ms` loop, which tells it once.
#[test]
fn the_server_prints_what_a_source_says_on_a_later_refresh() {
    let Some(remote) = procs::library("guatiao_source_remote") else {
        panic!("guatiao_source_remote is not built beside the server");
    };
    let dir = scratch("server_later_notes");
    let peers = dir.join("peers");
    std::fs::create_dir_all(&peers).unwrap();
    std::fs::write(dir.join("link.key"), "a key").unwrap();
    // Forward slashes: the path sits in JSON text.
    let config = format!(
        "{}={{\"dirs\": [\"{}\"]}}",
        remote.display(),
        peers.display().to_string().replace('\\', "/")
    );
    let (mut child, lines) = procs::start(
        Command::new(server_program())
            .args(["--listen", "tcp://127.0.0.1:0", "--security", "none"])
            .args(["--range", "127.0.0.1", "--key-file"])
            .arg(dir.join("link.key"))
            .args(["--refresh-ms", "100", "--source"])
            .arg(config),
    );
    let told = format!(
        "{}: lab: differs from the modern profile: allow_resumption = true (modern: false)",
        remote.display()
    );
    let mut said = String::new();
    let mut written = false;
    let until = Instant::now() + procs::DEADLINE;
    while !said.contains(&told) && Instant::now() < until {
        if !written && said.contains("serving tcp://") {
            std::fs::write(
                peers.join("lab.guatiao"),
                format!(
                    "type = \"remote\"\nname = \"lab\"\nconnect = \"tls://127.0.0.1:9\"\n\
                     security = \"mutual-tls\"\nidentity_file = \"lab.pem\"\n\
                     pins = [\"sha256:{}\"]\n[policy]\nallow_resumption = true\n",
                    "0".repeat(64)
                ),
            )
            .unwrap();
            written = true;
        }
        match lines.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => {
                said.push_str(&line);
                said.push('\n');
            }
            Err(_) if child.try_wait().unwrap().is_some() => break,
            Err(_) => {}
        }
    }
    // Several more refreshes, which tell nothing new.
    let more = Instant::now() + Duration::from_secs(1);
    while Instant::now() < more {
        if let Ok(line) = lines.recv_timeout(Duration::from_millis(100)) {
            said.push_str(&line);
            said.push('\n');
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    assert!(written, "the server never said it serves: {said}");
    assert!(said.contains(&told), "{said}");
    assert_eq!(said.matches(&told).count(), 1, "told once: {said}");
    let _ = std::fs::remove_dir_all(&dir);
}

// What a server and two clients wrote in their state directories when this
// crate kept them by path: throwaway keys, each block's base64 without its
// armor, so that no source file holds a key block.
/// The server's certificate.
const OLD_SERVER: &str = "\
MIIBfTCCASKgAwIBAgIUJa3v99Jg3pWhrSb64P8400KqnzswCgYIKoZIzj0EAwIw\n\
FTETMBEGA1UEAwwKY29xdWktcGVlcjAgFw03NTAxMDEwMDAwMDBaGA80MDk2MDEw\n\
MTAwMDAwMFowFTETMBEGA1UEAwwKY29xdWktcGVlcjBZMBMGByqGSM49AgEGCCqG\n\
SM49AwEHA0IABNXjyytvFc4EQEwQvhXGgcbJ/bbDJXmaFipa0OExvgmWDUs6WMa3\n\
88p0SVPOTslVZ/3dgjIEuCJvlMDsY+q7gw+jTjBMMB0GA1UdEQQWMBSCEmNvcXVp\n\
LXBlZXIuaW52YWxpZDAdBgNVHQ4EFgQUmSpnzc/7cF6bdaLJxyqWlcKfv0AwDAYD\n\
VR0TAQH/BAIwADAKBggqhkjOPQQDAgNJADBGAiEA5fzBbg9KwaUgx3E/lVs5DDx3\n\
SM3PF29J6NUFI3hqXQQCIQCC7Xk0AMIMEXcLCovm2cDGy9os4DoA8P8jrsFnKo7w\n\
DQ==";
/// Its key.
const OLD_SERVER_KEY: &str = "\
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgBkf285fHaGo0BqIK\n\
oGxCKzpHpNQAMwMQKQnnxlQQA8+hRANCAATV48srbxXOBEBMEL4VxoHGyf22wyV5\n\
mhYqWtDhMb4Jlg1LOljGt/PKdElTzk7JVWf93YIyBLgib5TA7GPqu4MP";
/// The certificate of the client it had accepted.
const OLD_CLIENT: &str = "\
MIIBfTCCASKgAwIBAgIUKjRo8oDsxyDYF1HHv8saGw/4W2AwCgYIKoZIzj0EAwIw\n\
FTETMBEGA1UEAwwKY29xdWktcGVlcjAgFw03NTAxMDEwMDAwMDBaGA80MDk2MDEw\n\
MTAwMDAwMFowFTETMBEGA1UEAwwKY29xdWktcGVlcjBZMBMGByqGSM49AgEGCCqG\n\
SM49AwEHA0IABIAv9zuKZpCHSLN1Exl/eUNDN8/tykVpNQcpFtpxfIvy6LTOEVTU\n\
IRPXGWq0wcujQREWGkPqB40iEAe5f+cHiE2jTjBMMB0GA1UdEQQWMBSCEmNvcXVp\n\
LXBlZXIuaW52YWxpZDAdBgNVHQ4EFgQUBoim2o1lysmtqSNy+UPbaXGryA4wDAYD\n\
VR0TAQH/BAIwADAKBggqhkjOPQQDAgNJADBGAiEA1IZASrpIxnHkXUGHtNBT8DhL\n\
hlw/VVxpnkpCF7YI3mgCIQDjjmZ7emhjPs9SW/oB1ULYl4v8/Bjd6MRGC7o1lZna\n\
xg==";
/// Its key.
const OLD_CLIENT_KEY: &str = "\
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgPqtkMgzCq0pNwoPO\n\
y+mB9ZKQesno95V7z+0eoy7IohehRANCAASAL/c7imaQh0izdRMZf3lDQzfP7cpF\n\
aTUHKRbacXyL8ui0zhFU1CET1xlqtMHLo0ERFhpD6geNIhAHuX/nB4hN";
/// The certificate of the client that was waiting.
const OLD_STRANGER: &str = "\
MIIBfDCCASKgAwIBAgIUSKou3ECXriVKIW+FSLZQmBt4vHYwCgYIKoZIzj0EAwIw\n\
FTETMBEGA1UEAwwKY29xdWktcGVlcjAgFw03NTAxMDEwMDAwMDBaGA80MDk2MDEw\n\
MTAwMDAwMFowFTETMBEGA1UEAwwKY29xdWktcGVlcjBZMBMGByqGSM49AgEGCCqG\n\
SM49AwEHA0IABK28Sd61GCCDvr96hZGQhWP+CzcMN+WlpEsz+42x6auQ73BgycOA\n\
x/bKoHzxVVzQhBW/CX9Q4aNXtmxV1jgf3VujTjBMMB0GA1UdEQQWMBSCEmNvcXVp\n\
LXBlZXIuaW52YWxpZDAdBgNVHQ4EFgQUlmx5cioxy28ZIe3NSPjFCWbx9U4wDAYD\n\
VR0TAQH/BAIwADAKBggqhkjOPQQDAgNIADBFAiEAzugqv8hotWrsQxmsomlzJXww\n\
7LEB606slpEk9/2d7q0CIEfuTkTzIcu4dD7T+uRKTjmk4aB/5OPzq8f+MjhuMeqE";
const OLD_SERVER_ID: &str = "c276f67db2a634f039a684723cedbb0424d27385b0e1d01f42e20c3c31042d88";
const OLD_CLIENT_ID: &str = "5379e05cd25bf5bbaf8dca3bb45a9f5374360dfb5c486c9ae7502aa00ff09571";
const OLD_STRANGER_ID: &str = "7ac39f21f7eb7e19d988eadcb70fb7a68d793ea536abae307246eecf5af89f43";

fn armored(label: &str, body: &str) -> String {
    format!("-----BEGIN {label}-----\n{body}\n-----END {label}-----\n")
}

/// A `state_dir` written by path keeps working through the settings and the
/// server's commands: both identities, the peers each side had accepted and
/// the client that was waiting.
#[test]
fn a_state_directory_written_by_path_keeps_working() {
    let Some(derived) = procs::library("derived_greeter") else {
        panic!("derived_greeter is not built: `cargo build -p derived_greeter` first");
    };
    let dir = scratch("written_by_path");
    let (server, client) = (dir.join("server"), dir.join("client"));
    let identity = |certificate: &str, key: &str| {
        armored("CERTIFICATE", certificate) + &armored("PRIVATE KEY", key)
    };
    let (server_pem, client_pem) = (
        identity(OLD_SERVER, OLD_SERVER_KEY),
        identity(OLD_CLIENT, OLD_CLIENT_KEY),
    );
    for state in [&server, &client] {
        std::fs::create_dir_all(state.join("peers/accepted")).unwrap();
        std::fs::create_dir_all(state.join("peers/waiting")).unwrap();
    }
    let accepted = |state: &Path, id: &str| state.join(format!("peers/accepted/{id}.pem"));
    let peer = |certificate| format!("Method: tls\n{}", armored("CERTIFICATE", certificate));
    std::fs::write(server.join("identity.pem"), &server_pem).unwrap();
    std::fs::write(client.join("identity.pem"), &client_pem).unwrap();
    std::fs::write(accepted(&server, OLD_CLIENT_ID), peer(OLD_CLIENT)).unwrap();
    std::fs::write(accepted(&client, OLD_SERVER_ID), peer(OLD_SERVER)).unwrap();
    let waiting = server.join(format!("peers/waiting/{OLD_STRANGER_ID}.pem"));
    std::fs::write(
        &waiting,
        format!("Source: 127.0.0.1:54532\n{}", peer(OLD_STRANGER)),
    )
    .unwrap();

    let (mut child, lines) = procs::start(
        Command::new(server_program())
            .args(["--listen", "tls://127.0.0.1:0", "--state-dir"])
            .arg(&server)
            .arg("--kinds")
            .arg(kinds_json())
            .arg("--load")
            .arg(&derived),
    );
    let first = lines
        .recv_timeout(procs::DEADLINE)
        .expect("the server says where it serves");
    let serving = first.split("serving tls://").nth(1);
    let (address, rest) = serving
        .and_then(|s| s.split_once(" as "))
        .unwrap_or_else(|| panic!("{first}"));
    assert!(
        rest.starts_with(&format!("sha256:{OLD_SERVER_ID}")),
        "{first}"
    );

    // No pins: the client trusts the server its own store had accepted.
    let mut config = guatiao::Map::new();
    config.set("connect", format!("tls://{address}").as_str());
    config.set("state_dir", client.display().to_string().as_str());
    let linked = common::from_config(&config).unwrap();
    let (registry, refused) = refresh(&linked);
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(registry.offers::<dyn Greeter>().count(), 2);
    drop(registry);
    linked.disconnect();

    let operator = |words: &[&str]| {
        procs::run(
            Command::new(server_program())
                .arg("--state-dir")
                .arg(&server)
                .args(words),
        )
    };
    let (ok, said) = operator(&["--waiting"]);
    assert!(
        ok && said.contains(&format!("sha256:{OLD_STRANGER_ID} from 127.0.0.1:54532")),
        "{said}"
    );
    let (ok, said) = operator(&["--accept", &format!("sha256:{OLD_STRANGER_ID}")]);
    assert!(ok, "{said}");
    assert!(!waiting.exists());
    assert!(accepted(&server, OLD_STRANGER_ID).is_file());

    let _ = child.kill();
    let _ = child.wait();
    let read = |state: &Path| std::fs::read_to_string(state.join("identity.pem")).unwrap();
    assert_eq!((read(&server), read(&client)), (server_pem, client_pem));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A server no client has reached yet has an empty waiting list, and a
/// directory no server keeps its state in is refused.
#[test]
fn the_waiting_list_is_empty_until_a_client_comes() {
    let dir = scratch("nobody_yet");
    let waiting = |state: &Path| {
        procs::run(
            Command::new(server_program())
                .arg("--state-dir")
                .arg(state)
                .arg("--waiting"),
        )
    };
    let (ok, said) = waiting(&dir);
    assert!(!ok && said.contains("no trust store there"), "{said}");

    let mut config = guatiao::Map::new();
    config.set("connect", "tls://127.0.0.1:9");
    config.set("state_dir", dir.display().to_string().as_str());
    common::from_config(&config).unwrap();
    assert!(dir.join("identity.pem").is_file());
    let (ok, said) = waiting(&dir);
    assert!(ok && said.trim().is_empty(), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Mutual TLS between this process and a `guatiao-remote-server` child:
/// the first link waits, the operator accepts the client with the
/// server's own command, the next link calls the greeter it loaded.
#[test]
fn pairing_across_two_processes_through_the_servers_commands() {
    let Some(derived) = procs::library("derived_greeter") else {
        panic!("derived_greeter is not built: `cargo build -p derived_greeter` first");
    };
    let dir = scratch("two_processes");
    let (server_dir, client_dir) = (dir.join("server"), dir.join("client"));
    let (mut child, lines) = procs::start(
        Command::new(server_program())
            .args(["--listen", "tls://127.0.0.1:0", "--state-dir"])
            .arg(&server_dir)
            .arg("--kinds")
            .arg(kinds_json())
            .arg("--load")
            .arg(&derived),
    );
    let first = lines
        .recv_timeout(procs::DEADLINE)
        .expect("the server says where it serves");
    let serving = first
        .split("serving tls://")
        .nth(1)
        .unwrap_or_else(|| panic!("{first}"));
    let (address, rest) = serving.split_once(" as ").unwrap();
    let server_fp: PeerId = rest.split(',').next().unwrap().parse().unwrap();

    let client = TlsConfig::open(Folder::at(&client_dir))
        .unwrap()
        .pins([server_fp]);
    let me = client.fingerprint();
    let source = source(address, &client);
    let (_, refused) = refresh(&source);
    assert!(
        refused.iter().any(|r| r.contains(&me.canonical())),
        "{refused:?}"
    );

    let waiting = || {
        procs::run(
            Command::new(server_program())
                .arg("--state-dir")
                .arg(&server_dir)
                .arg("--waiting"),
        )
    };
    common::eventually("the client is listed as waiting", || {
        waiting().1.contains(&me.canonical())
    });
    let (ok, said) = waiting();
    assert!(ok && said.contains(" from 127.0.0.1:"), "{said}");
    let (ok, said) = procs::run(
        Command::new(server_program())
            .arg("--state-dir")
            .arg(&server_dir)
            .arg("--accept")
            .arg(me.canonical()),
    );
    assert!(ok, "{said}");

    let (registry, refused) = refresh(&source);
    assert!(refused.is_empty(), "{refused:?}");
    let greeter = registry
        .offers::<dyn Greeter>()
        .next()
        .expect("derived_greeter's greeter")
        .shared()
        .unwrap();
    assert!(greeter.greet("across").is_ok());
    assert_eq!(
        source.link().unwrap().peer_id(),
        Some(server_fp.canonical().as_str())
    );
    drop(greeter);
    drop(registry);
    source.disconnect();
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
}

/// The secure level from a source file's configuration, as a host in any
/// language hands it over.
#[test]
fn a_configuration_map_reaches_the_secure_level() {
    let dir = scratch("config");
    let server = TlsConfig::open(Folder::at(dir.join("server"))).unwrap();
    let client = TlsConfig::open(Folder::at(dir.join("client"))).unwrap();
    TrustStore::open(Folder::at(dir.join("server")))
        .accept_key(&coqui_peer_tls::certificate_key(client.identity().certificate_der()).unwrap())
        .unwrap();
    let address = listen(&server, secure_server());

    let mut config = guatiao::Map::new();
    config.set("connect", format!("tcp://{address}").as_str());
    config.set("security", "mutual-tls");
    config.set(
        "state_dir",
        dir.join("client").display().to_string().as_str(),
    );
    let mut pins = guatiao::List::new();
    pins.push(server.fingerprint().to_base32_grouped().as_str());
    config.set("pins", pins);
    let mut policy = guatiao::Map::new();
    policy.set("profile", "modern");
    policy.set("check_validity", true);
    config.set("policy", policy);
    let source = common::from_config(&config).unwrap();
    let (registry, refused) = refresh(&source);
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(greeting(&registry), "hello, tls");

    // A policy key it does not know is refused, naming the policy.
    let mut wrong = guatiao::Map::new();
    wrong.set("tls_version", "1.3");
    config.set("policy", wrong);
    let refused = common::from_config(&config).unwrap_err();
    assert!(
        refused.message().contains("not a TLS policy"),
        "{}",
        refused.message()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A host sees every setting that differs from the modern policy that its own
/// configuration and its peer manifests name, by peer, as the server
/// binary prints its own.
#[test]
fn a_host_sees_the_settings_its_configuration_differs_in() {
    let dir = scratch("found");
    let identity = dir.join("host.pem");
    let mut config = guatiao::Map::new();
    config.set("connect", "tls://127.0.0.1:9");
    config.set("security", "mutual-tls");
    config.set("identity_file", identity.display().to_string().as_str());
    let pin = format!("sha256:{}", "0".repeat(64));
    let mut pins = guatiao::List::new();
    pins.push(pin.as_str());
    config.set("pins", pins);
    let source = common::from_config(&config).unwrap();
    assert!(
        source.tls_differences().is_empty(),
        "{:?}",
        source.tls_differences()
    );

    let mut policy = guatiao::Map::new();
    policy.set("profile", "modern");
    policy.set("allow_resumption", true);
    config.set("policy", policy.clone());
    let source = common::from_config(&config).unwrap();
    let found = source.tls_differences();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "");
    assert_eq!(found[0].1.setting, "allow_resumption");

    // No TLS runs at none, so no policy holds.
    let mut plain = guatiao::Map::new();
    plain.set("connect", "tcp://127.0.0.1:9");
    plain.set("security", "none");
    plain.set("key", "a key");
    plain.set("policy", policy);
    let source = common::from_config(&plain).unwrap();
    assert!(
        source.tls_differences().is_empty(),
        "{:?}",
        source.tls_differences()
    );

    // A peer manifest's own policy, under the peer's name, once a refresh
    // has read it.
    let peers = dir.join("peers");
    std::fs::create_dir_all(&peers).unwrap();
    std::fs::write(
        peers.join("lab.guatiao"),
        format!(
            "type = \"remote\"\nname = \"lab\"\nconnect = \"tls://127.0.0.1:9\"\n\
             security = \"mutual-tls\"\nidentity_file = \"lab.pem\"\npins = [\"{pin}\"]\n\
             [policy]\nprofile = \"modern\"\nallow_resumption = true\n"
        ),
    )
    .unwrap();
    let mut described = guatiao::Map::new();
    let mut dirs = guatiao::List::new();
    dirs.push(peers.display().to_string().as_str());
    described.set("dirs", dirs);
    let source = common::from_config(&described).unwrap();
    assert!(
        source.tls_differences().is_empty(),
        "nothing read before a refresh"
    );
    let _ = refresh(&source);
    let found = source.tls_differences();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "lab");
    assert_eq!(found[0].1.setting, "allow_resumption");
    let _ = std::fs::remove_dir_all(&dir);
}

/// TLS 1.3 only is the default here, as `TlsConfig::new` holds a side to,
/// although coqui-peer-tls's own default allows TLS 1.2 too: a `policy`
/// map naming no `profile` starts from `modern`, and TLS 1.2 is listed
/// among the settings a policy can differ in.
#[test]
fn a_policy_naming_no_profile_is_tls_1_3_only_and_tls_1_2_is_a_difference() {
    use guatiao_source_remote::config::policy_of;
    let mut unnamed = guatiao::Map::new();
    unnamed.set("allow_resumption", true);
    let policy = policy_of(&guatiao::Value::from(unnamed)).unwrap();
    assert_eq!(policy.tls_versions, Policy::modern().tls_versions);
    assert!(policy.allow_resumption, "the fields named are kept");

    let mut named = guatiao::Map::new();
    named.set("profile", "intermediate");
    let intermediate = policy_of(&guatiao::Value::from(named)).unwrap();
    assert_eq!(
        intermediate.tls_versions,
        Policy::intermediate().tls_versions
    );

    let config = TlsConfig::new(Identity::generate().unwrap());
    assert!(
        config.tls_differences().is_empty(),
        "{:?}",
        config.tls_differences()
    );
    let found = config.policy(intermediate).tls_differences();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].setting, "tls_versions");

    // The presets' former names are refused.
    for old in ["strict", "compatible"] {
        let mut named = guatiao::Map::new();
        named.set("profile", old);
        assert!(policy_of(&guatiao::Value::from(named)).is_err(), "{old}");
    }
}

/// What the policy differs in reaches the host as the refresh's notes, which
/// is how a host in any language sees it: once, about the peer, in words
/// and as a detail, even when the peer cannot be reached.
#[test]
fn a_host_is_told_what_its_policy_differs_in_by_the_refresh() {
    let mut config = guatiao::Map::new();
    config.set("connect", "tls://127.0.0.1:9");
    config.set("security", "server-tls");
    let mut pins = guatiao::List::new();
    pins.push(format!("sha256:{}", "0".repeat(64)).as_str());
    config.set("pins", pins);
    let mut policy = guatiao::Map::new();
    policy.set("allow_resumption", true);
    config.set("policy", policy);
    let source = common::from_config(&config).unwrap();
    let mut registry = Registry::new("host", "1.0");
    registry.add_source("remote", source.clone()).unwrap();

    let first = registry.refresh();
    assert_eq!(first.refused.len(), 1, "nobody listens: {first:?}");
    assert_eq!(first.notes.len(), 1, "{first:?}");
    let (from, note) = &first.notes[0];
    assert_eq!(from, "remote");
    assert_eq!(note.subject(), "");
    assert_eq!(
        note.text(),
        "differs from the modern profile: allow_resumption = true (modern: false)"
    );
    let mut detail = guatiao::Map::new();
    detail.set("setting", "allow_resumption");
    detail.set("value", "true");
    detail.set("modern", "false");
    assert_eq!(note.detail(), &detail);

    let second = registry.refresh();
    assert!(second.notes.is_empty(), "told once: {second:?}");
}

/// A manifest's identity file made by the first refresh leaves the peer
/// as it was: the next refresh neither replaces it nor reports it again.
#[test]
fn an_identity_file_the_first_refresh_makes_leaves_the_peer_as_it_was() {
    let dir = scratch("identity_made");
    let pin = format!("sha256:{}", "0".repeat(64));
    std::fs::write(
        dir.join("lab.guatiao"),
        format!(
            "type = \"remote\"\nname = \"lab\"\nconnect = \"tls://127.0.0.1:9\"\n\
             security = \"mutual-tls\"\nidentity_file = \"lab.pem\"\npins = [\"{pin}\"]\n"
        ),
    )
    .unwrap();
    let mut config = guatiao::Map::new();
    let mut dirs = guatiao::List::new();
    dirs.push(dir.display().to_string().as_str());
    config.set("dirs", dirs);
    let source = common::from_config(&config).unwrap();
    let (mut registry, refused) = refresh(&source);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(dir.join("lab.pem").is_file(), "the identity is made");
    let refreshed = registry.refresh();
    assert!(
        refreshed.is_empty(),
        "reported once while it stays away: {refreshed:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_secure_level_over_a_transport_that_proves_no_peer_is_refused() {
    let mut config = guatiao::Map::new();
    config.set("connect", "tls://127.0.0.1:9");
    config.set("security", "none");
    let refused = common::from_config(&config).unwrap_err();
    assert!(refused.message().contains("`tls://` runs TLS"));
    // In Rust, a link at the secure level over memory proves no peer.
    let source = RemoteSource::new(
        Box::new(common::Memory(secure_server())),
        LinkOptions::new(Trust::Secure),
    );
    let e = source.link().unwrap_err();
    assert!(
        e.message().contains("transport that proves the peer"),
        "{}",
        e.message()
    );
}

/// A peer manifest names a secure peer: its pins, its policy and the
/// identity this host presents to it, by a path beside the manifest.
#[test]
fn a_peer_manifest_names_a_secure_peer() {
    let dir = scratch("manifest");
    let server = TlsConfig::open(Folder::at(dir.join("server"))).unwrap();
    let address = listen(&server, secure_server());
    let peers = dir.join("peers");
    std::fs::create_dir_all(&peers).unwrap();
    let client = Identity::open_or_create(&Folder::at(&peers), "lab.identity.pem").unwrap();
    TrustStore::open(Folder::at(dir.join("server")))
        .accept_key(&coqui_peer_tls::certificate_key(client.certificate_der()).unwrap())
        .unwrap();
    std::fs::write(
        peers.join("lab.guatiao"),
        format!(
            "type = \"remote\"\nname = \"lab\"\nconnect = \"tls://{address}\"\n\
             identity_file = \"lab.identity.pem\"\npins = [\"{}\"]\n\n[policy]\nprofile = \"modern\"\n",
            server.fingerprint()
        ),
    )
    .unwrap();
    let mut config = guatiao::Map::new();
    let mut dirs = guatiao::List::new();
    dirs.push(peers.display().to_string().as_str());
    config.set("dirs", dirs);
    let source = common::from_config(&config).unwrap();
    let mut registry = Registry::new("host", "1.0");
    registry.add_source("peers", source).unwrap();
    let refreshed = registry.refresh();
    assert!(refreshed.refused.is_empty(), "{refreshed:?}");
    assert_eq!(refreshed.loaded.len(), 1, "{refreshed:?}");
    assert_eq!(greeting(&registry), "hello, tls");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_token_the_server_requires_is_required_at_mutual_tls_too() {
    let (server_id, client_id) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let server = TlsConfig::new(server_id.clone()).pins([client_id.fingerprint()]);
    let client = TlsConfig::new(client_id).pins([server_id.fingerprint()]);
    let address = listen(
        &server,
        common::server(LinkOptions::new(Trust::Secure).token("t0k")),
    );
    let with = RemoteSource::new(
        Box::new(TlsConnect::new(&address, &client).unwrap()),
        LinkOptions::new(Trust::Secure).token("t0k"),
    );
    let (registry, refused) = refresh(&with);
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(greeting(&registry), "hello, tls");
    let e = source(&address, &client).link().unwrap_err();
    assert_eq!(e.status, guatiao::Status::GUATIAO_ERR_BAD_VALUE, "{e:?}");
    assert!(e.message().contains("token"), "{}", e.message());
}
