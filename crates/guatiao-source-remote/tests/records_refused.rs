// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A kind lending records crosses no process: the server leaves it, and
//! every kind opening it, out of its catalog and serves the provider's
//! other kinds; a client handed one anyway refuses it by name.

mod common;

use core::time::Duration;
use std::io;

use common::Memory;
use guatiao::Alloc;
use guatiao::library::{Object, ProviderError, Registry};
use guatiao::value::convert::TryAsRef;
use guatiao_source_remote::protocol::catalog::{Catalog, TableEntry};
use guatiao_source_remote::protocol::{self, Frame};
use guatiao_source_remote::transport::{Connect, Connection, FrameRead};
use guatiao_source_remote::{Kinds, LinkOptions, RemoteSource, Server, Trust};

#[derive(guatiao::RecordLayout, Default)]
#[repr(C)]
pub struct Unit {
    start: i64,
}

// SAFETY: a plain number; the layout is the derive's.
unsafe impl guatiao::Record for Unit {}

#[guatiao::kind(object, records(Unit = 0xa0a9_20d8))]
pub trait Run: Send {
    /// Fills `units`.
    fn pull(&mut self, units: &mut [Unit]) -> Result<u64, ProviderError>;
}

/// Reaches `Run` through what it answers.
#[guatiao::kind]
pub trait Converter: Send + Sync {
    /// A new run.
    fn open(&self) -> Result<Object<dyn Run>, ProviderError>;
}

/// Every language carries it.
#[guatiao::kind]
pub trait Plain: Send + Sync {
    /// A number.
    fn n(&self) -> u32;
}

struct Running;

impl Run for Running {
    fn pull(&mut self, units: &mut [Unit]) -> Result<u64, ProviderError> {
        Ok(units.len() as u64)
    }
}

#[derive(Default, guatiao::Provider)]
#[provider(Plain, Converter)]
pub struct Both;

impl Plain for Both {
    fn n(&self) -> u32 {
        7
    }
}

impl Converter for Both {
    fn open(&self) -> Result<Object<dyn Run>, ProviderError> {
        Ok(Running.into_object())
    }
}

guatiao::local_providers!(id = "records", version = "1.0.0", providers = [Both]);

const SENTENCE: &str =
    "`converter` opens a `run`: slot `pull` takes records (`Unit`), which only Rust and C carry";

fn server() -> Server {
    let mut registry = Registry::new("server", "1.0");
    registry
        .register_local("records", library)
        .expect("registers")
        .loaded()
        .expect("loaded");
    Server::new(registry, Kinds::new(), LinkOptions::new(Trust::Local))
}

#[test]
fn the_server_serves_a_providers_other_kinds_and_not_one_opening_records() {
    let source = RemoteSource::new(
        Box::new(Memory(server())),
        LinkOptions::new(Trust::Local).timeout(Some(Duration::from_secs(5))),
    );
    let catalog =
        Catalog::from_value(&source.link().unwrap().list().expect("listed")).expect("a catalog");
    let tables: Vec<&str> = catalog
        .libraries
        .iter()
        .flat_map(|l| &l.providers)
        .flat_map(|p| &p.tables)
        .map(|t| t.kind.as_str())
        .collect();
    assert_eq!(tables, ["plain"]);

    let registry = common::host(&source);
    let plain = registry
        .offers::<dyn Plain>()
        .next()
        .expect("the plain kind is served")
        .shared()
        .unwrap();
    assert_eq!(plain.n(), 7);
    assert!(registry.offers::<dyn Converter>().next().is_none());
}

/// Lists a `converter` table beside every provider's own in the catalog
/// the client reads.
struct AddConverter(Box<dyn FrameRead>);

impl FrameRead for AddConverter {
    fn read_frame(&mut self, buf: &mut Vec<u8>, max: usize) -> io::Result<bool> {
        let got = self.0.read_frame(buf, max)?;
        if !got {
            return Ok(got);
        }
        let Ok(Frame::Reply {
            call,
            status: 0,
            body,
        }) = Frame::decode(buf, Alloc::rust())
        else {
            return Ok(true);
        };
        let Some(mut catalog) = protocol::catalog_of(body, Alloc::rust())
            .ok()
            .and_then(|v| Catalog::from_value(&v).ok())
            .filter(|c| !c.libraries.is_empty())
        else {
            return Ok(true);
        };
        for p in catalog.libraries.iter_mut().flat_map(|l| &mut l.providers) {
            p.tables.push(TableEntry {
                kind: "converter".to_string(),
                table: 999,
                slots: vec!["open".to_string()],
                generations: None,
            });
        }
        let mut reply = Vec::new();
        protocol::put_catalog(&mut reply, &catalog.to_value()).unwrap();
        let mut out = Vec::new();
        Frame::Reply {
            call,
            status: 0,
            body: &reply,
        }
        .encode(&mut out, usize::MAX)
        .unwrap();
        *buf = out[4..].to_vec();
        Ok(true)
    }

    fn set_timeout(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        self.0.set_timeout(timeout)
    }
}

struct Tampered(Server);

impl Connect for Tampered {
    fn connect(&self) -> io::Result<Connection> {
        let host = Memory(self.0.clone()).connect()?;
        Ok(Connection {
            reader: Box::new(AddConverter(host.reader)),
            ..host
        })
    }

    fn describe(&self) -> String {
        "memory, a converter added".to_string()
    }
}

#[test]
fn a_client_handed_a_kind_opening_records_refuses_it_by_name() {
    let server = server();
    // The server describes both kinds, as it read them from the provider.
    let plain = RemoteSource::new(
        Box::new(Memory(server.clone())),
        LinkOptions::new(Trust::Local),
    );
    let kinds = Catalog::from_value(&plain.link().unwrap().list().unwrap())
        .unwrap()
        .kinds;
    let named: Vec<&str> = kinds
        .iter()
        .filter_map(|k| TryAsRef::<guatiao::Map>::try_as_ref(k)?.get("name"))
        .filter_map(TryAsRef::<str>::try_as_ref)
        .collect();
    assert!(
        named.contains(&"converter") && named.contains(&"run"),
        "{named:?}"
    );

    let source = RemoteSource::new(
        Box::new(Tampered(server)),
        LinkOptions::new(Trust::Local).timeout(Some(Duration::from_secs(5))),
    );
    let mut registry = Registry::new("host", "1.0");
    registry
        .add_source("remote", source.clone())
        .expect("the source is added");
    let refreshed = registry.refresh();
    let said = format!("{refreshed:?}");
    assert!(refreshed.loaded.is_empty(), "{said}");
    assert!(
        said.contains("cannot be served as `converter`") && said.contains(SENTENCE),
        "{said}"
    );
}
