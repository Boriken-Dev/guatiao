// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The device's side: a registry's providers, served over links.
//!
//! A [`Server`] owns a [`Registry`] and the descriptions of the kinds it
//! serves: those it is given, and those each provider carries of its own.
//! A link lists the catalog, opens a library (which holds its providers
//! for that link until it closes the library or the link ends), and calls
//! their tables through the descriptions. A provider of a kind with no
//! description is not served.

#![forbid(unsafe_code)]

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use guatiao::library::kind::InstantiateError;
use guatiao::library::kind::{
    Answer, Arg, Caller, DescribedRemote, KindDescription, SlotDescription,
};
use guatiao::library::{Provider, ProviderError, Refreshed, Registry};
use guatiao::value::convert::ToValue;
use guatiao::{Status, Value};
use guatiao_bridge::Kinds;
use guatiao_libffi::Libffi;

use crate::link::{Handler, Inner, Instance, Link, LinkError, LinkOptions, Proxies, Setup, Table};
use crate::lock;
use crate::protocol::catalog::{Catalog, LibraryEntry, ProviderEntry, TableEntry};
use crate::transport::Connection;

/// A library's tables held for a link, by id and where each is served from.
type HeldTables = Vec<(u64, TableKey, Arc<dyn Table>)>;

/// Whether two slots are called alike, in the same generation: their docs
/// aside.
fn same_call(a: &SlotDescription, b: &SlotDescription) -> bool {
    a.name() == b.name()
        && a.since() == b.since()
        && a.required() == b.required()
        && a.fallible() == b.fallible()
        && a.args() == b.args()
        && a.answer() == b.answer()
}

/// Whether a table built for one description is called rightly through
/// the other: the same name and floor hash, and the shorter the longer as
/// it was up to one of its generations, every slot and generation hash.
/// Docs do not count.
fn agree(a: &KindDescription, b: &KindDescription) -> bool {
    let (short, long) = if a.slots().len() <= b.slots().len() {
        (a, b)
    } else {
        (b, a)
    };
    // The longer's next slot, if any, opens the generation after the
    // shorter's last.
    let ends_together = match long.slots().get(short.slots().len()) {
        None => short.generations() == long.generations(),
        Some(next) => next.since() as usize == short.generations().len() + 1,
    };
    a.name() == b.name()
        && a.object() == b.object()
        && a.floor_hash() == b.floor_hash()
        && long.generations().starts_with(short.generations())
        && ends_together
        && short
            .slots()
            .iter()
            .zip(long.slots())
            .all(|(x, y)| same_call(x, y))
}

/// The kinds a server serves: those it was given, then those providers'
/// own documents add as each is first served. A name keeps the
/// description it became known by for the server's life; a provider's
/// at another generation of it agrees, and is served through the known
/// one.
struct Known {
    kinds: Arc<Kinds>,
    /// Each kind as the catalog lists it, in the order it became known.
    values: Vec<Value>,
}

impl Known {
    fn new(kinds: Kinds) -> Known {
        let values = kinds
            .names()
            .filter_map(|name| kinds.get(name)?.to_value().ok())
            .collect();
        Known {
            kinds: Arc::new(kinds),
            values,
        }
    }

    /// Adds the kinds `own` describes that are not known yet. False, adding
    /// nothing, when one disagrees with a kind known by that name.
    fn learn(&mut self, own: &[KindDescription]) -> bool {
        let mut fresh: Vec<(&KindDescription, Value)> = Vec::new();
        for kind in own {
            let known = self.kinds.get(kind.name()).map(|k| &**k);
            let seen = fresh
                .iter()
                .map(|(k, _)| *k)
                .find(|k| k.name() == kind.name());
            match known.or(seen) {
                Some(known) if agree(known, kind) => {}
                Some(_) => return false,
                None => match kind.to_value() {
                    Ok(value) => fresh.push((kind, value)),
                    Err(_) => return false,
                },
            }
        }
        if fresh.is_empty() {
            return true;
        }
        let mut kinds = (*self.kinds).clone();
        for (kind, value) in fresh {
            if kinds.add(kind.clone()).is_err() {
                return false;
            }
            self.values.push(value);
        }
        self.kinds = Arc::new(kinds);
        true
    }
}

/// One provider table, held open for a link.
struct Held {
    remote: DescribedRemote,
    /// Whether the provider keeps a default instance to call: one built
    /// only from a configuration has a null `ctx`, which a table must not
    /// be called with.
    default: bool,
}

impl Table for Held {
    fn kind(&self) -> &Arc<KindDescription> {
        self.remote.kind()
    }

    fn call(&self, slot: usize, args: Vec<Arg<'_>>) -> Result<Answer, ProviderError> {
        if !self.default {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_NULL,
                "the provider keeps no default instance: build one with INSTANTIATE",
            ));
        }
        self.remote.call(slot, args)
    }
}

/// One table of an instance a link's peer asked for: it calls through the
/// instance, which stays built until the last table over it is dropped.
struct InstanceTable {
    remote: DescribedRemote,
}

impl Table for InstanceTable {
    fn kind(&self) -> &Arc<KindDescription> {
        self.remote.kind()
    }

    fn call(&self, slot: usize, args: Vec<Arg<'_>>) -> Result<Answer, ProviderError> {
        self.remote.call(slot, args)
    }
}

/// What one link has opened.
#[derive(Default)]
struct Opened {
    /// By library id and stamp: the table ids it holds.
    libraries: BTreeMap<(String, String), Vec<u64>>,
    tables: BTreeMap<u64, Arc<dyn Table>>,
    /// Where each table of `tables` is served from.
    origins: BTreeMap<u64, TableKey>,
}

/// A table's place in the catalog.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct TableKey {
    library: String,
    stamp: String,
    provider: String,
    kind: String,
}

struct ServerInner {
    registry: Mutex<Registry>,
    known: Mutex<Known>,
    callers: Mutex<BTreeMap<String, Arc<Caller>>>,
    proxies: Proxies,
    /// Per library key, how many times it has loaded while served: part
    /// of its stamp.
    generations: Mutex<BTreeMap<String, u64>>,
    ids: Mutex<(BTreeMap<TableKey, u64>, u64)>,
    links: Mutex<BTreeMap<usize, Opened>>,
    /// Every link running, kept until it ends.
    live: Mutex<BTreeMap<usize, Arc<Link>>>,
    /// Connections in their handshake, each by its closer, under a number
    /// of its own; and the last number given.
    handshaking: Mutex<(BTreeMap<u64, Closer>, u64)>,
    /// How many times `end_links` has run.
    ends: AtomicU64,
    /// Runs in `serve` between reading `ends` and keeping the closer: where
    /// a test puts an `end_links`.
    #[cfg(test)]
    between: Mutex<Option<Box<dyn Fn() + Send>>>,
}

/// A registry's providers, served over links.
#[derive(Clone)]
pub struct Server {
    inner: Arc<ServerInner>,
    options: LinkOptions,
}

impl core::fmt::Debug for Server {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Server")
            .field("options", &self.options)
            .field("links", &lock(&self.inner.links).len())
            .finish()
    }
}

/// Ends a connection from another thread.
type Closer = Arc<dyn Fn() + Send + Sync>;

/// A connection's place among those in their handshake, given up when its
/// handshake is over, however it ends.
struct Handshaking<'a> {
    inner: &'a ServerInner,
    n: Option<u64>,
}

impl Drop for Handshaking<'_> {
    fn drop(&mut self) {
        if let Some(n) = self.n {
            lock(&self.inner.handshaking).0.remove(&n);
        }
    }
}

/// Whether a provider's table of `kind` is listed and held: an object
/// kind is reached through what answers it, and a kind only Rust and C
/// carry is not served at all, the provider's other kinds still are.
fn served_alone(kind: &KindDescription) -> bool {
    !kind.object() && kind.only_rust_and_c().is_none()
}

fn link_key(link: &Arc<Inner>) -> usize {
    Arc::as_ptr(link).addr()
}

impl ServerInner {
    fn caller(&self, kind: &Arc<KindDescription>) -> Result<Arc<Caller>, ProviderError> {
        let mut callers = lock(&self.callers);
        if let Some(c) = callers.get(kind.name()) {
            return Ok(Arc::clone(c));
        }
        let c =
            Arc::new(Caller::new(Arc::clone(kind), &Libffi).map_err(|e| {
                ProviderError::new(Status::GUATIAO_ERR_UNSUPPORTED, &e.to_string())
            })?);
        callers.insert(kind.name().to_string(), Arc::clone(&c));
        Ok(c)
    }

    fn table_id(&self, key: TableKey) -> u64 {
        let mut ids = lock(&self.ids);
        if let Some(id) = ids.0.get(&key) {
            return *id;
        }
        ids.1 += 1;
        let id = ids.1;
        ids.0.insert(key, id);
        id
    }

    fn stamp(&self, key: &str, version: &str) -> String {
        let generation = lock(&self.generations).get(key).copied().unwrap_or(0);
        format!("{key}#{version}#{generation}")
    }

    /// The kinds `p` is served through, after learning those its own
    /// document adds; `None` leaves it out. A document that cannot be read
    /// counts as none.
    fn kinds_for(&self, p: &Provider) -> Option<Arc<Kinds>> {
        let own = p.kind_descriptions().unwrap_or_default();
        let mut known = lock(&self.known);
        known.learn(&own).then(|| Arc::clone(&known.kinds))
    }

    /// Every kind known now.
    fn kinds(&self) -> Arc<Kinds> {
        Arc::clone(&lock(&self.known).kinds)
    }

    /// Gives `link` every kind known now. Under the lock, so a link's
    /// kinds only grow, whichever of its requests finishes last.
    fn give_kinds(&self, link: &Arc<Inner>) {
        let known = lock(&self.known);
        link.set_kinds(Arc::clone(&known.kinds));
    }

    fn catalog(&self) -> Result<Catalog, ProviderError> {
        let registry = lock(&self.registry);
        // Every provider's document is read first, so a provider describing
        // nothing is served through another's, whichever comes first.
        let served: Vec<bool> = registry
            .all()
            .iter()
            .map(|p| self.kinds_for(p).is_some())
            .collect();
        let kinds = self.kinds();
        let mut libraries = Vec::new();
        for loaded in registry.loaded() {
            let key: &str = &loaded.key;
            let stamp = self.stamp(key, &loaded.version);
            let mut providers = Vec::new();
            let here = registry.all().iter().zip(&served);
            for (p, _) in here.filter(|(p, served)| **served && p.library() == key) {
                let mut tables = Vec::new();
                for kind_name in p.kinds() {
                    let Some(kind) = kinds.get(kind_name) else {
                        continue;
                    };
                    if !served_alone(kind) {
                        continue;
                    }
                    let Ok(remote) = DescribedRemote::new(p.view(), self.caller(kind)?) else {
                        continue;
                    };
                    let slots = kind
                        .slots()
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| remote.implements(*i))
                        .map(|(_, s)| s.name().to_string())
                        .collect();
                    tables.push(TableEntry {
                        kind: kind_name.clone(),
                        table: self.table_id(TableKey {
                            library: loaded.id.clone(),
                            stamp: stamp.clone(),
                            provider: p.id().to_string(),
                            kind: kind_name.clone(),
                        }),
                        slots,
                        generations: (!kind.generations().is_empty())
                            .then(|| remote.generations() as u64),
                    });
                }
                if tables.is_empty() {
                    continue;
                }
                providers.push(ProviderEntry {
                    id: p.id().to_string(),
                    name: p.display_name().to_string(),
                    meta: p.meta().cloned(),
                    create: p.view().builds_instances(),
                    config: p.config_schema().cloned(),
                    only_instances: !p.view().has_default_instance(),
                    tables,
                });
            }
            if providers.is_empty() {
                continue;
            }
            libraries.push(LibraryEntry {
                id: loaded.id.clone(),
                version: loaded.version.clone(),
                stamp,
                providers,
            });
        }
        Ok(Catalog {
            kinds: lock(&self.known).values.clone(),
            libraries,
        })
    }

    fn hold(&self, library: &str, stamp: &str) -> Result<HeldTables, ProviderError> {
        let registry = lock(&self.registry);
        let loaded = registry
            .loaded()
            .iter()
            .find(|l| l.id == library && self.stamp(&l.key, &l.version) == stamp)
            .ok_or_else(|| {
                ProviderError::new(
                    Status::GUATIAO_ERR_NOT_FOUND,
                    &format!("`{library}` is not served under that stamp: refresh"),
                )
            })?;
        let key: &str = &loaded.key;
        let mut held: HeldTables = Vec::new();
        for p in registry.all().iter().filter(|p| p.library() == key) {
            let Some(kinds) = self.kinds_for(p) else {
                continue;
            };
            for kind_name in p.kinds() {
                let Some(kind) = kinds.get(kind_name) else {
                    continue;
                };
                if !served_alone(kind) {
                    continue;
                }
                let Ok(remote) = DescribedRemote::new(p.view(), self.caller(kind)?) else {
                    continue;
                };
                let at = TableKey {
                    library: library.to_string(),
                    stamp: stamp.to_string(),
                    provider: p.id().to_string(),
                    kind: kind_name.clone(),
                };
                let id = self.table_id(at.clone());
                let default = p.view().has_default_instance();
                held.push((id, at, Arc::new(Held { remote, default })));
            }
        }
        Ok(held)
    }
}

impl Handler for ServerInner {
    fn list(&self, link: &Arc<Inner>) -> Result<Value, ProviderError> {
        let catalog = self.catalog()?;
        // The link reads the objects of every kind its catalog lists.
        self.give_kinds(link);
        Ok(catalog.to_value())
    }

    fn open(&self, link: &Arc<Inner>, library: &str, stamp: &str) -> Result<(), ProviderError> {
        let held = self.hold(library, stamp)?;
        self.give_kinds(link);
        link.note_kinds(held.iter().map(|(_, _, t)| Arc::clone(t.kind())).collect());
        let mut links = lock(&self.links);
        let opened = links.entry(link_key(link)).or_default();
        let key = (library.to_string(), stamp.to_string());
        if opened.libraries.contains_key(&key) {
            return Ok(());
        }
        let ids = held.iter().map(|(id, _, _)| *id).collect();
        for (id, at, table) in held {
            opened.tables.insert(id, table);
            opened.origins.insert(id, at);
        }
        opened.libraries.insert(key, ids);
        Ok(())
    }

    fn close(&self, link: &Arc<Inner>, library: &str, stamp: &str) {
        let dropped = {
            let mut links = lock(&self.links);
            let Some(opened) = links.get_mut(&link_key(link)) else {
                return;
            };
            let ids = opened
                .libraries
                .remove(&(library.to_string(), stamp.to_string()))
                .unwrap_or_default();
            ids.into_iter()
                .filter_map(|id| {
                    opened.origins.remove(&id);
                    opened.tables.remove(&id)
                })
                .collect::<Vec<_>>()
        };
        drop(dropped);
    }

    fn instantiate(
        &self,
        link: &Arc<Inner>,
        table: u64,
        config: &Value,
    ) -> Result<Instance, ProviderError> {
        // Only a provider of a library this link opened.
        let at = lock(&self.links)
            .get(&link_key(link))
            .and_then(|o| o.origins.get(&table))
            .cloned()
            .ok_or_else(|| {
                ProviderError::new(
                    Status::GUATIAO_ERR_NOT_FOUND,
                    "no such table on this link: the library is not open, or has gone",
                )
            })?;
        // The registry is locked only to find the provider: building an
        // instance runs its code, which may be slow or call back here.
        let (view, served) = {
            let registry = lock(&self.registry);
            let loaded = registry
                .loaded()
                .iter()
                .find(|l| l.id == at.library && self.stamp(&l.key, &l.version) == at.stamp)
                .ok_or_else(|| {
                    ProviderError::new(
                        Status::GUATIAO_ERR_GONE,
                        &format!("`{}` is not served under that stamp any more", at.library),
                    )
                })?;
            let key: &str = &loaded.key;
            let p = registry
                .all()
                .iter()
                .find(|p| p.library() == key && p.id() == at.provider)
                .ok_or_else(|| {
                    ProviderError::new(Status::GUATIAO_ERR_GONE, "the provider is not served now")
                })?;
            let kinds = self.kinds_for(p).ok_or_else(|| {
                ProviderError::new(Status::GUATIAO_ERR_GONE, "the provider is not served now")
            })?;
            // The kinds the catalog lists for it, as `hold` serves them.
            let mut served = Vec::new();
            for kind_name in p.kinds() {
                let Some(kind) = kinds.get(kind_name) else {
                    continue;
                };
                if !served_alone(kind) {
                    continue;
                }
                let caller = self.caller(kind)?;
                // A kind whose table does not fit is not in the catalog either.
                if DescribedRemote::new(p.view(), Arc::clone(&caller)).is_err() {
                    continue;
                }
                served.push((kind_name.clone(), caller));
            }
            (p.view().clone(), served)
        };
        let p = &view;
        let mut served = served.into_iter();
        let (first_kind, first_caller) = served.next().ok_or_else(|| {
            ProviderError::new(
                Status::GUATIAO_ERR_NOT_FOUND,
                "the provider serves no table",
            )
        })?;
        let first = DescribedRemote::instantiate(p, first_caller, config).map_err(
            |e: InstantiateError| match e {
                InstantiateError::Refused(e) => e,
                other => ProviderError::new(other.status(), &other.to_string()),
            },
        )?;
        let key_of = |kind: &str| TableKey {
            kind: kind.to_string(),
            ..at.clone()
        };
        let mut siblings = Vec::new();
        for (kind_name, caller) in served {
            let remote = first
                .sibling(p, caller)
                .map_err(|e| ProviderError::new(Status::GUATIAO_ERR_WRONG_KIND, &e.to_string()))?;
            siblings.push((kind_name, remote));
        }
        let mut made: Instance = vec![(
            self.table_id(key_of(&first_kind)),
            Arc::new(InstanceTable { remote: first }),
        )];
        for (kind_name, remote) in siblings {
            made.push((
                self.table_id(key_of(&kind_name)),
                Arc::new(InstanceTable { remote }),
            ));
        }
        Ok(made)
    }

    fn table(&self, link: &Arc<Inner>, id: u64) -> Option<Arc<dyn Table>> {
        lock(&self.links)
            .get(&link_key(link))
            .and_then(|o| o.tables.get(&id))
            .cloned()
    }

    fn table_kind(&self, _link: &Arc<Inner>, id: u64) -> Option<Arc<KindDescription>> {
        let kind = lock(&self.ids)
            .0
            .iter()
            .find(|(_, table)| **table == id)
            .map(|(key, _)| key.kind.clone())?;
        self.kinds().get(&kind).cloned()
    }

    fn ended(&self, link: &Arc<Inner>) {
        let opened = lock(&self.links).remove(&link_key(link));
        drop(opened);
        let live = lock(&self.live).remove(&link_key(link));
        drop(live);
    }
}

/// Lets a link's handler be the server's own, shared state.
struct Handle(Arc<ServerInner>);

impl Handler for Handle {
    fn list(&self, link: &Arc<Inner>) -> Result<Value, ProviderError> {
        self.0.list(link)
    }
    fn open(&self, link: &Arc<Inner>, library: &str, stamp: &str) -> Result<(), ProviderError> {
        self.0.open(link, library, stamp)
    }
    fn close(&self, link: &Arc<Inner>, library: &str, stamp: &str) {
        self.0.close(link, library, stamp);
    }
    fn instantiate(
        &self,
        link: &Arc<Inner>,
        table: u64,
        config: &Value,
    ) -> Result<Instance, ProviderError> {
        self.0.instantiate(link, table, config)
    }
    fn table(&self, link: &Arc<Inner>, id: u64) -> Option<Arc<dyn Table>> {
        self.0.table(link, id)
    }
    fn table_kind(&self, link: &Arc<Inner>, id: u64) -> Option<Arc<KindDescription>> {
        self.0.table_kind(link, id)
    }
    fn ended(&self, link: &Arc<Inner>) {
        self.0.ended(link);
    }
}

impl Server {
    /// Serves `registry`'s providers to links set up with `options`, each
    /// kind through the description `kinds` gives of it, else through
    /// the one the first provider serving it carries. A provider whose own
    /// description of a kind is called otherwise than the one served (docs
    /// and slots past the shorter aside) is left out, as is one of a kind
    /// described by neither.
    pub fn new(registry: Registry, kinds: Kinds, options: LinkOptions) -> Server {
        Server {
            inner: Arc::new(ServerInner {
                registry: Mutex::new(registry),
                known: Mutex::new(Known::new(kinds)),
                callers: Mutex::new(BTreeMap::new()),
                proxies: Proxies::new(),
                generations: Mutex::new(BTreeMap::new()),
                ids: Mutex::new((BTreeMap::new(), 0)),
                links: Mutex::new(BTreeMap::new()),
                live: Mutex::new(BTreeMap::new()),
                handshaking: Mutex::new((BTreeMap::new(), 0)),
                ends: AtomicU64::new(0),
                #[cfg(test)]
                between: Mutex::new(None),
            }),
            options,
        }
    }

    /// The options its links are set up with.
    pub fn options(&self) -> &LinkOptions {
        &self.options
    }

    /// Sets up a link over `conn` and serves it on its own threads. The
    /// server keeps the link until either side ends it, or
    /// [`end_links`](Server::end_links) does, during its handshake too.
    pub fn serve(&self, mut conn: Connection) -> Result<Arc<Link>, LinkError> {
        let ends = self.inner.ends.load(Ordering::Acquire);
        #[cfg(test)]
        if let Some(between) = &*lock(&self.inner.between) {
            between();
        }
        let n = conn.closer.take().map(|close| {
            let close: Closer = Arc::from(close);
            let n = {
                let mut handshaking = lock(&self.inner.handshaking);
                handshaking.1 += 1;
                let n = handshaking.1;
                handshaking.0.insert(n, Arc::clone(&close));
                n
            };
            // An `end_links` that counted itself before the closer was kept
            // may have looked for it before too.
            if self.inner.ends.load(Ordering::Acquire) != ends {
                close();
            }
            conn.closer = Some(Box::new(move || close()));
            n
        });
        let held = Handshaking {
            inner: &self.inner,
            n,
        };
        let link = Link::server(
            conn,
            &self.options,
            Setup {
                handler: Arc::new(Handle(Arc::clone(&self.inner))),
                proxies: self.inner.proxies.clone(),
                kinds: self.inner.kinds(),
                name: "guatiao-source-remote server".to_string(),
            },
        );
        drop(held);
        let link = Arc::new(link?);
        let key = link_key(link.inner());
        lock(&self.inner.live).insert(key, Arc::clone(&link));
        if self.inner.ends.load(Ordering::Acquire) != ends {
            // `end_links` ran while its handshake did, and may have missed it.
            link.end();
        }
        if !link.alive() {
            // It ended before it was kept: nothing will remove it now.
            lock(&self.inner.live).remove(&key);
        }
        Ok(link)
    }

    /// Ends every link, and every connection still in its handshake: their
    /// calls in flight answer `GONE`, and a handshake waiting on a silent
    /// client ends at once, on every transport.
    pub fn end_links(&self) {
        self.inner.ends.fetch_add(1, Ordering::AcqRel);
        let live = core::mem::take(&mut *lock(&self.inner.live));
        for link in live.values() {
            link.end();
        }
        let handshaking: Vec<_> = lock(&self.inner.handshaking).0.values().cloned().collect();
        for close in handshaking {
            close();
        }
    }

    /// How many links are running.
    pub fn links(&self) -> usize {
        lock(&self.inner.live).len()
    }

    /// Refreshes the registry's sources. A library that loads again is
    /// served under a new stamp, so a host refreshing next opens it anew.
    pub fn refresh(&self) -> Refreshed {
        let refreshed = lock(&self.inner.registry).refresh();
        let mut generations = lock(&self.inner.generations);
        for served in &refreshed.loaded {
            *generations.entry(served.key.clone()).or_insert(0) += 1;
        }
        refreshed
    }

    /// The registry, locked: load, register or retire through it.
    pub fn registry(&self) -> MutexGuard<'_, Registry> {
        lock(&self.inner.registry)
    }

    /// How many links have libraries open.
    pub fn links_holding(&self) -> usize {
        lock(&self.inner.links)
            .values()
            .filter(|o| !o.libraries.is_empty())
            .count()
    }

    /// Handles this server's providers hold on its peers' objects.
    pub fn objects_out(&self) -> usize {
        self.inner.proxies.live()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document() -> serde_json::Value {
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples/greeter_kind/include/greeter_kind.kinds.json"),
        )
        .unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn read(document: &serde_json::Value) -> Vec<KindDescription> {
        KindDescription::document_json(&document.to_string()).unwrap()
    }

    /// The example kinds, the greeter's doc replaced by `doc`.
    fn kinds(doc: &str) -> Vec<KindDescription> {
        let mut document = document();
        document["kinds"][0]["doc"] = doc.into();
        read(&document)
    }

    fn greeter(known: &Known) -> Option<String> {
        known
            .kinds
            .get("greeter")
            .and_then(|k| k.doc().map(str::to_string))
    }

    #[test]
    fn a_provider_calling_a_kind_otherwise_is_left_out() {
        let mut known = Known::new(Kinds::new());
        assert!(known.learn(&kinds("Greets by name.")));
        assert_eq!(known.values.len(), 5, "every kind listed once");
        assert!(known.learn(&kinds("Greets by name.")), "the same again");
        assert_eq!(known.values.len(), 5);

        // Called otherwise: `greet` takes bytes.
        let mut other = document();
        other["kinds"][0]["slots"][0]["args"][0]["type"] = "bytes".into();
        assert!(!known.learn(&read(&other)));
        assert_eq!(known.values.len(), 5);
    }

    #[test]
    fn docs_do_not_count_and_a_slot_fewer_disagrees() {
        let mut known = Known::new(Kinds::new());
        assert!(known.learn(&kinds("Greets by name.")));
        assert!(known.learn(&kinds("Greets otherwise.")), "a doc differs");
        let mut shorter = document();
        let slots = shorter["kinds"][0]["slots"].as_array_mut().unwrap();
        let last = slots.pop().unwrap();
        assert_eq!(last["required"], false, "an optional slot");
        assert!(!known.learn(&read(&shorter)), "a slot fewer");
        assert_eq!(greeter(&known).as_deref(), Some("Greets by name."));
    }

    fn shelf(dir: &str) -> serde_json::Value {
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples/shelf_kind")
                .join(dir)
                .join("include/shelf_kind.kinds.json"),
        )
        .unwrap();
        serde_json::from_str(&text).unwrap()
    }

    /// A kind that grew: the description as it was born and as it is now
    /// are one kind, either known first, and the first is kept.
    #[test]
    fn a_description_at_another_generation_agrees_where_one_ends() {
        let born = read(&shelf("born"));
        let grown = read(&shelf(""));
        for (first, then) in [(&born, &grown), (&grown, &born)] {
            let mut known = Known::new(Kinds::new());
            assert!(known.learn(first));
            assert!(known.learn(then));
            let shelf = known.kinds.get("shelf").unwrap();
            assert_eq!(shelf.slots().len(), first[0].slots().len());
        }

        // Cut inside a generation: the longer's next slot is of the same
        // generation as the shorter's last.
        let mut longer = shelf("");
        let mut extra = longer["kinds"][0]["slots"][2].clone();
        extra["name"] = "label".into();
        longer["kinds"][0]["slots"]
            .as_array_mut()
            .unwrap()
            .push(extra);
        let mut known = Known::new(Kinds::new());
        assert!(known.learn(&grown));
        assert!(!known.learn(&read(&longer)), "cut inside generation 1");

        // Another generation 1: its hash differs.
        let mut other = shelf("");
        other["kinds"][0]["generations"][0] = 7.into();
        assert!(!known.learn(&read(&other)), "another generation 1");
        let mut known = Known::new(Kinds::new());
        assert!(known.learn(&born));
        assert!(
            known.learn(&read(&other)),
            "the kind as born says nothing of generation 1"
        );
    }

    #[test]
    fn a_document_naming_a_kind_twice_lists_it_once() {
        let mut twice = document();
        let first = twice["kinds"][0].clone();
        twice["kinds"].as_array_mut().unwrap().push(first);
        let mut known = Known::new(Kinds::new());
        assert!(known.learn(&read(&twice)));
        assert_eq!(known.values.len(), 5);
    }

    #[test]
    fn a_given_description_is_the_one_served() {
        let mut given = Kinds::new();
        for kind in kinds("Greets as given.") {
            given.add(kind).unwrap();
        }
        let mut known = Known::new(given);
        assert!(known.learn(&kinds("Greets by name.")));
        assert_eq!(greeter(&known).as_deref(), Some("Greets as given."));
        assert_eq!(known.values.len(), 5, "nothing added over the given");
        let mut other = document();
        other["kinds"][0]["slots"][0]["args"][0]["type"] = "bytes".into();
        assert!(!known.learn(&read(&other)), "called otherwise than given");
    }

    #[cfg(feature = "tcp")]
    #[test]
    fn links_ended_before_a_handshake_keeps_its_closer_still_end_it() {
        use crate::acl::{Acl, Action, Rule};
        use crate::protocol::Trust;
        use crate::transport::tcp::{Accepted, TcpListen};
        use core::time::Duration;
        use std::time::Instant;

        let options = LinkOptions::new(Trust::Trusted)
            .key(b"a key")
            .handshake_timeout(Duration::from_secs(5));
        let server = Server::new(Registry::new("server", "1.0"), Kinds::new(), options);
        let ending = server.clone();
        *lock(&server.inner.between) = Some(Box::new(move || ending.end_links()));
        let mut acl = Acl::default();
        acl.push(Rule::new(Action::Permit, "127.0.0.1".parse().unwrap()));
        let listener = TcpListen::bind("127.0.0.1:0", acl).unwrap();
        // Connected, and never says HELLO.
        let _silent = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let Accepted::Connection(conn) = listener.accept().unwrap() else {
            panic!("a permitted source");
        };
        let started = Instant::now();
        assert!(server.serve(conn).is_err());
        let took = started.elapsed();
        assert!(
            took < Duration::from_secs(2),
            "waited out the handshake: {took:?}"
        );
    }
}
