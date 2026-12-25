// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The handshake's arithmetic: nonces, and the trusted level's proof of a
//! pre-shared key, HMAC-SHA256 over a label and both nonces, each side
//! proving it to the other.

use guatiao::value::convert::{FromValue, TryAsRef};
use guatiao::{Map, Value};

use crate::protocol::WIRE_HASH;

/// A link's pre-shared key: held as coqui-peer-psk holds one, zeroed when
/// dropped and never shown, and never empty.
#[cfg(feature = "tcp")]
pub(crate) type Key = coqui_peer_psk::PskKey;
/// Without `tcp` no proof is made, and a key is only whether one was given.
#[cfg(not(feature = "tcp"))]
pub(crate) type Key = alloc::sync::Arc<[u8]>;

/// `bytes` as a link's key; none for an empty one, which proves nothing.
pub(crate) fn key_of(bytes: &[u8]) -> Option<Key> {
    #[cfg(feature = "tcp")]
    return Key::new(bytes).ok();
    #[cfg(not(feature = "tcp"))]
    return (!bytes.is_empty()).then(|| Key::from(bytes));
}

/// Which end of the link a proof is of.
#[cfg(feature = "tcp")]
pub(crate) use coqui_peer_psk::Side;

/// Sixteen bytes no peer can predict, where the build can make them.
pub(crate) fn nonce() -> [u8; 16] {
    #[cfg(feature = "tcp")]
    {
        let mut out = [0u8; 16];
        getrandom::fill(&mut out).expect("the operating system's random source");
        out
    }
    // Only the trusted level reads a nonce, and it needs `tcp`.
    #[cfg(not(feature = "tcp"))]
    [0u8; 16]
}

/// The proof of `key` for `side` over both nonces.
#[cfg(feature = "tcp")]
pub(crate) fn proof(side: Side, key: &Key, client: &[u8; 16], server: &[u8; 16]) -> Vec<u8> {
    coqui_peer_psk::proof(side, key, client, server).to_vec()
}

/// Whether `given` is the proof of `key`, compared in constant time.
#[cfg(feature = "tcp")]
pub(crate) fn proves(
    side: Side,
    key: &Key,
    client: &[u8; 16],
    server: &[u8; 16],
    given: &[u8],
) -> bool {
    coqui_peer_psk::verify(side, key, client, server, given)
}

/// The token a server requires, kept as it compares a client's with it:
/// with `tcp` (every transport a peer on another machine reaches) its
/// SHA-256 digest, made once, so a comparison runs over 32 bytes whatever
/// either token's length; without, the token itself, every peer being on
/// this machine.
#[derive(Clone)]
pub(crate) struct Required {
    #[cfg(feature = "tcp")]
    digest: [u8; 32],
    #[cfg(not(feature = "tcp"))]
    token: alloc::sync::Arc<[u8]>,
}

#[cfg(feature = "tcp")]
fn digest(token: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(token).into()
}

/// Whether two byte strings are the same, every byte compared whatever
/// they hold.
fn same(a: &[u8], b: &[u8]) -> bool {
    let alike = a.len() == b.len();
    #[cfg(test)]
    COMPARED.with(|c| c.set(if alike { a.len() } else { 0 }));
    alike && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
std::thread_local! {
    /// How many bytes the last comparison on this thread went over.
    static COMPARED: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

impl Required {
    pub(crate) fn new(token: &str) -> Required {
        Required {
            #[cfg(feature = "tcp")]
            digest: digest(token.as_bytes()),
            #[cfg(not(feature = "tcp"))]
            token: alloc::sync::Arc::from(token.as_bytes()),
        }
    }

    /// Whether `given` is the token required.
    pub(crate) fn is(&self, given: &[u8]) -> bool {
        #[cfg(feature = "tcp")]
        return same(&digest(given), &self.digest);
        #[cfg(not(feature = "tcp"))]
        same(given, &self.token)
    }

    /// Whether a client presenting `given` is admitted: never one
    /// presenting none, whatever the token required.
    pub(crate) fn admits(&self, given: Option<&str>) -> bool {
        given.is_some_and(|given| self.is(given.as_bytes()))
    }
}

/// Whether a token is empty or only white space, which proves nothing.
pub(crate) fn blank(token: &str) -> bool {
    token.trim().is_empty()
}

/// The wire a HELLO's or WELCOME's options state ([`WIRE_HASH`]), when they
/// do.
pub(crate) fn wire_of(options: &Value) -> Option<u32> {
    let map = TryAsRef::<Map>::try_as_ref(options)?;
    u32::from_value(map.get("wire")?).ok()
}

/// What one side offers in its HELLO or WELCOME.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Offer {
    pub(crate) max_frame: usize,
    pub(crate) max_calls: usize,
    pub(crate) token: Option<String>,
}

impl Offer {
    pub(crate) fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.set("max_frame", self.max_frame as u64);
        map.set("max_calls", self.max_calls as u64);
        map.set("wire", WIRE_HASH);
        if let Some(token) = &self.token {
            map.set("token", token.as_str());
        }
        Value::from(map)
    }

    /// Reads an offer; a missing number takes `fallback`'s.
    pub(crate) fn from_value(value: &Value, fallback: &Offer) -> Offer {
        let map = TryAsRef::<Map>::try_as_ref(value);
        let number = |key: &str, default: usize| {
            map.and_then(|m| m.get(key))
                .and_then(|v| u64::from_value(v).ok())
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(default)
        };
        Offer {
            max_frame: number("max_frame", fallback.max_frame),
            max_calls: number("max_calls", fallback.max_calls),
            token: map
                .and_then(|m| m.get("token"))
                .and_then(TryAsRef::<str>::try_as_ref)
                .map(str::to_string),
        }
    }
}

#[cfg(all(test, feature = "tcp"))]
mod tests {
    use super::*;

    #[test]
    fn a_proof_holds_only_for_its_key_side_and_nonces() {
        let (c, s) = ([1u8; 16], [2u8; 16]);
        let key = key_of(b"key").unwrap();
        let p = proof(Side::Server, &key, &c, &s);
        assert_eq!(p.len(), 32);
        assert!(proves(Side::Server, &key, &c, &s, &p));
        assert!(!proves(
            Side::Server,
            &key_of(b"other").unwrap(),
            &c,
            &s,
            &p
        ));
        assert!(!proves(Side::Client, &key, &c, &s, &p));
        assert!(!proves(Side::Server, &key, &s, &c, &p));
        assert!(!proves(Side::Server, &key, &c, &s, &p[..31]));
    }

    #[test]
    fn an_empty_key_is_no_key() {
        assert!(key_of(b"").is_none());
    }

    /// The shared vectors every language's proofs are checked against.
    #[test]
    fn proofs_match_the_shared_vectors() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/vectors/remote.json"
        ))
        .unwrap();
        let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
        let unhex = |s: &str| -> Vec<u8> {
            (0..s.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
                .collect()
        };
        for v in doc["proofs"].as_array().unwrap() {
            let side = match v["label"].as_str().unwrap() {
                "guatiao-remote server" => Side::Server,
                "guatiao-remote client" => Side::Client,
                other => panic!("a label no side has: {other}"),
            };
            let key = key_of(&unhex(v["key"].as_str().unwrap())).unwrap();
            let nonce =
                |name: &str| -> [u8; 16] { unhex(v[name].as_str().unwrap()).try_into().unwrap() };
            let (client, server) = (nonce("client"), nonce("server"));
            let hex = unhex(v["hex"].as_str().unwrap());
            assert_eq!(proof(side, &key, &client, &server), hex, "{}", v["name"]);
            assert!(proves(side, &key, &client, &server, &hex));
        }
    }

    #[test]
    fn nonces_differ() {
        assert_ne!(nonce(), nonce());
    }
}

#[cfg(test)]
mod offer_tests {
    use super::*;

    #[test]
    fn an_offer_round_trips_and_fills_what_is_missing() {
        let offer = Offer {
            max_frame: 1 << 20,
            max_calls: 8,
            token: Some("t".into()),
        };
        assert_eq!(Offer::from_value(&offer.to_value(), &offer), offer);
        let fallback = Offer {
            max_frame: 5,
            max_calls: 6,
            token: None,
        };
        assert_eq!(Offer::from_value(&Value::null(), &fallback), fallback);
    }

    #[test]
    fn a_token_is_the_one_required_and_no_other() {
        let required = Required::new("abc");
        assert!(required.is(b"abc"));
        assert!(!required.is(b"abd"));
        assert!(!required.is(b"ab"));
        assert!(!required.is(b"abcd"));
        assert!(!required.is(b""));
    }

    #[test]
    fn a_client_presenting_no_token_is_never_admitted() {
        assert!(!Required::new("").admits(None));
        assert!(!Required::new("abc").admits(None));
        assert!(Required::new("abc").admits(Some("abc")));
        assert!(blank("") && blank(" \t\r\n") && !blank(" t "));
    }

    /// A network peer timing its refusals learns nothing of the token's
    /// length: every comparison runs over as many bytes.
    #[cfg(feature = "tcp")]
    #[test]
    fn every_comparison_runs_over_as_many_bytes_whatever_the_lengths() {
        let required = Required::new("a token of some length");
        for given in [
            "",
            "a",
            "a token",
            "a token of some length",
            &"x".repeat(1000),
        ] {
            let _ = required.is(given.as_bytes());
            assert_eq!(COMPARED.with(core::cell::Cell::get), 32, "{given:?}");
        }
    }
}
