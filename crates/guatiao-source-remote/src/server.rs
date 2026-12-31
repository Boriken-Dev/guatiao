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
//! description is not served. A [`PerLinkServer`] serves each link from a
//! registry of its own, made once the link's peer passed the handshake.

#![forbid(unsafe_code)]

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use guatiao::library::kind::InstantiateError;
use guatiao::library::kind::{
    Answer, Arg, Caller, DescribedRemote, KindDescription, SlotDescription,
};
use guatiao::library::{Provider, ProviderError, Refreshed, Registry};
use guatiao::value::convert::ToValue;
use guatiao::{Status, Value};
use guatiao_bridge::Kinds;
use guatiao_libffi::Libffi;

use crate::link::{
    Handler, Inner, Instance, Keep, Link, LinkError, LinkOptions, Proxies, Setup, Table,
};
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

/// A registry as it is served: what its catalog and tables are made from.
struct Scope {
    registry: Mutex<Registry>,
    known: Mutex<Known>,
    callers: Mutex<BTreeMap<String, Arc<Caller>>>,
    /// Per library key, how many times it has loaded while served: part
    /// of its stamp.
    generations: Mutex<BTreeMap<String, u64>>,
    ids: Mutex<(BTreeMap<TableKey, u64>, u64)>,
}

/// What one link is served from, from its handshake until it ends.
struct Served {
    state: Mutex<Made>,
    changed: Condvar,
}

enum Made {
    /// The link's registry is being made.
    Making,
    Ready(Arc<Scope>),
    /// The link has ended: it is served nothing.
    Ended,
}

impl Served {
    fn new(made: Made) -> Arc<Served> {
        Arc::new(Served {
            state: Mutex::new(made),
            changed: Condvar::new(),
        })
    }

    /// The registry made for the link; dropped here if the link has ended.
    fn made(&self, scope: Arc<Scope>) {
        let unused = {
            let mut state = lock(&self.state);
            if matches!(*state, Made::Making) {
                *state = Made::Ready(scope);
                None
            } else {
                Some(scope)
            }
        };
        self.changed.notify_all();
        drop(unused);
    }

    /// What the link is served from, if it is now.
    fn now(&self) -> Option<Arc<Scope>> {
        match &*lock(&self.state) {
            Made::Ready(scope) => Some(Arc::clone(scope)),
            Made::Making | Made::Ended => None,
        }
    }

    /// As [`now`](Served::now), waiting while the registry is being made.
    fn wait(&self) -> Result<Arc<Scope>, ProviderError> {
        let mut state = lock(&self.state);
        loop {
            match &*state {
                Made::Ready(scope) => return Ok(Arc::clone(scope)),
                Made::Ended => return Err(ended_link()),
                Made::Making => {
                    state = self
                        .changed
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            }
        }
    }

    fn end(&self) {
        let held = core::mem::replace(&mut *lock(&self.state), Made::Ended);
        self.changed.notify_all();
        // Outside the lock: the last holder of a link's registry drops it.
        drop(held);
    }
}

fn ended_link() -> ProviderError {
    ProviderError::new(Status::GUATIAO_ERR_GONE, "the link ended")
}

/// A running link, and what it is served from.
type Live = (Arc<Link>, Arc<Served>);

/// What every link of a server shares, whatever it is served from.
struct ServerInner {
    proxies: Proxies,
    links: Mutex<BTreeMap<usize, Opened>>,
    /// Every link running, kept until it ends.
    live: Mutex<BTreeMap<usize, Live>>,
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
    scope: Arc<Scope>,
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

/// What makes a link's registry, its error in words.
type Make = dyn Fn(&Link) -> Result<Registry, String> + Send + Sync;

/// Providers served over links, each link from a registry of its own
/// ([`Server::for_each_link`]).
#[derive(Clone)]
pub struct PerLinkServer {
    inner: Arc<ServerInner>,
    make: Arc<Make>,
    kinds: Arc<Kinds>,
    options: LinkOptions,
}

impl core::fmt::Debug for PerLinkServer {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PerLinkServer")
            .field("options", &self.options)
            .field("links", &self.inner.links())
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

impl Scope {
    fn new(registry: Registry, kinds: Kinds) -> Scope {
        Scope {
            registry: Mutex::new(registry),
            known: Mutex::new(Known::new(kinds)),
            callers: Mutex::new(BTreeMap::new()),
            generations: Mutex::new(BTreeMap::new()),
            ids: Mutex::new((BTreeMap::new(), 0)),
        }
    }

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

    /// The tables a link holds for one library, as it opens it.
    fn tables_of(&self, library: &str, stamp: &str) -> Result<HeldTables, ProviderError> {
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

    /// Builds an instance of the provider `at` names from `config`, with a
    /// table of it for each kind it serves.
    fn instantiate(&self, at: &TableKey, config: &Value) -> Result<Instance, ProviderError> {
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

    fn table_kind(&self, id: u64) -> Option<Arc<KindDescription>> {
        let kind = lock(&self.ids)
            .0
            .iter()
            .find(|(_, table)| **table == id)
            .map(|(key, _)| key.kind.clone())?;
        self.kinds().get(&kind).cloned()
    }

    fn refresh(&self) -> Refreshed {
        let refreshed = lock(&self.registry).refresh();
        let mut generations = lock(&self.generations);
        for served in &refreshed.loaded {
            *generations.entry(served.key.clone()).or_insert(0) += 1;
        }
        refreshed
    }
}

/// One link's handler: what the server shares, and what this link is served
/// from.
struct Handle {
    server: Arc<ServerInner>,
    served: Arc<Served>,
}

impl Handler for Handle {
    fn list(&self, link: &Arc<Inner>) -> Result<Value, ProviderError> {
        let scope = self.served.wait()?;
        let catalog = scope.catalog()?;
        // The link reads the objects of every kind its catalog lists.
        scope.give_kinds(link);
        Ok(catalog.to_value())
    }

    fn open(&self, link: &Arc<Inner>, library: &str, stamp: &str) -> Result<(), ProviderError> {
        let scope = self.served.wait()?;
        let held = scope.tables_of(library, stamp)?;
        scope.give_kinds(link);
        link.note_kinds(held.iter().map(|(_, _, t)| Arc::clone(t.kind())).collect());
        let mut links = lock(&self.server.links);
        // A link is marked ended before what it opened is taken: nothing is
        // added behind that.
        if !link.alive() {
            return Err(ended_link());
        }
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
            let mut links = lock(&self.server.links);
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
        let at = lock(&self.server.links)
            .get(&link_key(link))
            .and_then(|o| o.origins.get(&table))
            .cloned()
            .ok_or_else(|| {
                ProviderError::new(
                    Status::GUATIAO_ERR_NOT_FOUND,
                    "no such table on this link: the library is not open, or has gone",
                )
            })?;
        self.served.wait()?.instantiate(&at, config)
    }

    fn table(&self, link: &Arc<Inner>, id: u64) -> Option<Arc<dyn Table>> {
        lock(&self.server.links)
            .get(&link_key(link))
            .and_then(|o| o.tables.get(&id))
            .cloned()
    }

    fn table_kind(&self, _link: &Arc<Inner>, id: u64) -> Option<Arc<KindDescription>> {
        self.served.now()?.table_kind(id)
    }

    fn hold(&self, _link: &Arc<Inner>) -> Option<Keep> {
        self.served.now().map(|scope| scope as Keep)
    }

    fn ended(&self, link: &Arc<Inner>) {
        let opened = lock(&self.server.links).remove(&link_key(link));
        drop(opened);
        self.served.end();
        let live = lock(&self.server.live).remove(&link_key(link));
        drop(live);
    }
}

impl ServerInner {
    fn new() -> Arc<ServerInner> {
        Arc::new(ServerInner {
            proxies: Proxies::new(),
            links: Mutex::new(BTreeMap::new()),
            live: Mutex::new(BTreeMap::new()),
            handshaking: Mutex::new((BTreeMap::new(), 0)),
            ends: AtomicU64::new(0),
            #[cfg(test)]
            between: Mutex::new(None),
        })
    }

    /// Sets up a link over `conn`, served from `served`, and keeps it.
    fn serve(
        self: &Arc<Self>,
        mut conn: Connection,
        options: &LinkOptions,
        served: &Arc<Served>,
        kinds: Arc<Kinds>,
    ) -> Result<Arc<Link>, LinkError> {
        let ends = self.ends.load(Ordering::Acquire);
        #[cfg(test)]
        if let Some(between) = &*lock(&self.between) {
            between();
        }
        let n = conn.closer.take().map(|close| {
            let close: Closer = Arc::from(close);
            let n = {
                let mut handshaking = lock(&self.handshaking);
                handshaking.1 += 1;
                let n = handshaking.1;
                handshaking.0.insert(n, Arc::clone(&close));
                n
            };
            // An `end_links` that counted itself before the closer was kept
            // may have looked for it before too.
            if self.ends.load(Ordering::Acquire) != ends {
                close();
            }
            conn.closer = Some(Box::new(move || close()));
            n
        });
        let held = Handshaking { inner: self, n };
        let link = Link::server(
            conn,
            options,
            Setup {
                handler: Arc::new(Handle {
                    server: Arc::clone(self),
                    served: Arc::clone(served),
                }),
                proxies: self.proxies.clone(),
                kinds,
                name: "guatiao-source-remote server".to_string(),
            },
        );
        drop(held);
        let link = Arc::new(link?);
        let key = link_key(link.inner());
        lock(&self.live).insert(key, (Arc::clone(&link), Arc::clone(served)));
        if self.ends.load(Ordering::Acquire) != ends {
            // `end_links` ran while its handshake did, and may have missed it.
            link.end();
        }
        if !link.alive() {
            // It ended before it was kept: nothing will remove it now.
            let gone = lock(&self.live).remove(&key);
            drop(gone);
        }
        Ok(link)
    }

    fn end_links(&self) {
        self.ends.fetch_add(1, Ordering::AcqRel);
        let live = core::mem::take(&mut *lock(&self.live));
        for (link, _) in live.values() {
            link.end();
        }
        let handshaking: Vec<_> = lock(&self.handshaking).0.values().cloned().collect();
        for close in handshaking {
            close();
        }
    }

    fn links(&self) -> usize {
        lock(&self.live).len()
    }

    fn links_holding(&self) -> usize {
        lock(&self.links)
            .values()
            .filter(|o| !o.libraries.is_empty())
            .count()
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
            inner: ServerInner::new(),
            scope: Arc::new(Scope::new(registry, kinds)),
            options,
        }
    }

    /// Serves each link from a registry of its own, which `make` makes once
    /// the link's peer has passed the handshake, and never for one that
    /// failed it. Kinds are served as [`new`](Server::new) serves them, each
    /// link's registry deciding for itself those `kinds` does not give.
    ///
    /// `make` runs once for a link, on the thread that called
    /// [`serve`](PerLinkServer::serve), with no lock held: other links are
    /// set up and served meanwhile, and the peer's requests wait for it. A
    /// link that has ended already is made none. An `Err` ends the link: the
    /// peer is told the server could not serve it, and nothing of the error,
    /// which [`serve`](PerLinkServer::serve) returns. The registry is
    /// dropped once its link has ended and no call of the peer's runs. A
    /// call waiting in a provider keeps the registry, and
    /// [`Link::on_end`](crate::Link::on_end) is how to wake it.
    pub fn for_each_link<F, E>(make: F, kinds: Kinds, options: LinkOptions) -> PerLinkServer
    where
        F: Fn(&Link) -> Result<Registry, E> + Send + Sync + 'static,
        E: core::fmt::Display,
    {
        PerLinkServer {
            inner: ServerInner::new(),
            make: Arc::new(move |link: &Link| make(link).map_err(|e| e.to_string())),
            kinds: Arc::new(kinds),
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
    pub fn serve(&self, conn: Connection) -> Result<Arc<Link>, LinkError> {
        let served = Served::new(Made::Ready(Arc::clone(&self.scope)));
        self.inner
            .serve(conn, &self.options, &served, self.scope.kinds())
    }

    /// Ends every link, and every connection still in its handshake: their
    /// calls in flight answer `GONE`, and a handshake waiting on a silent
    /// client ends at once, on every transport.
    pub fn end_links(&self) {
        self.inner.end_links();
    }

    /// How many links are running.
    pub fn links(&self) -> usize {
        self.inner.links()
    }

    /// Refreshes the registry's sources. A library that loads again is
    /// served under a new stamp, so a host refreshing next opens it anew.
    pub fn refresh(&self) -> Refreshed {
        self.scope.refresh()
    }

    /// The registry, locked: load, register or retire through it.
    pub fn registry(&self) -> MutexGuard<'_, Registry> {
        lock(&self.scope.registry)
    }

    /// How many links have libraries open.
    pub fn links_holding(&self) -> usize {
        self.inner.links_holding()
    }

    /// Handles this server's providers hold on its peers' objects.
    pub fn objects_out(&self) -> usize {
        self.inner.proxies.live()
    }
}

/// Ends the link when `make` panics, so it does not stay up with its peer
/// waiting for a registry nobody will make.
struct EndIfPanicking<'a>(&'a Link);

impl Drop for EndIfPanicking<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.end();
        }
    }
}

impl PerLinkServer {
    /// The options its links are set up with.
    pub fn options(&self) -> &LinkOptions {
        &self.options
    }

    /// Sets up a link over `conn`, makes its registry and serves it on its
    /// own threads; returns once the registry is made. The handshake and the
    /// making run on the calling thread, so give each connection a thread of
    /// its own. [`LinkError::Registry`] when the registry could not be made,
    /// the link ended.
    pub fn serve(&self, conn: Connection) -> Result<Arc<Link>, LinkError> {
        let served = Served::new(Made::Making);
        let link = self
            .inner
            .serve(conn, &self.options, &served, Arc::clone(&self.kinds))?;
        if !link.alive() {
            return Ok(link);
        }
        let made = {
            let _panics = EndIfPanicking(&link);
            (self.make)(&link)
        };
        match made {
            Ok(registry) => {
                served.made(Arc::new(Scope::new(registry, (*self.kinds).clone())));
                Ok(link)
            }
            Err(why) => {
                link.inner().close_saying(
                    Status::GUATIAO_ERR_INTERNAL.into(),
                    "the server could not serve this link",
                );
                Err(LinkError::Registry(why))
            }
        }
    }

    /// As [`Server::end_links`].
    pub fn end_links(&self) {
        self.inner.end_links();
    }

    /// How many links are running, those whose registry is being made too.
    pub fn links(&self) -> usize {
        self.inner.links()
    }

    /// How many links have libraries open.
    pub fn links_holding(&self) -> usize {
        self.inner.links_holding()
    }

    /// Handles the providers of every link's registry hold on the peers'
    /// objects.
    pub fn objects_out(&self) -> usize {
        self.inner.proxies.live()
    }

    /// Refreshes the sources of every running link's registry, one after
    /// another, and answers what all of them changed, as
    /// [`Server::refresh`] does for its one.
    pub fn refresh(&self) -> Refreshed {
        let scopes: Vec<_> = lock(&self.inner.live)
            .values()
            .filter_map(|(_, served)| served.now())
            .collect();
        let mut all = Refreshed::default();
        for scope in scopes {
            let Refreshed {
                loaded,
                retired,
                skipped,
                refused,
                notes,
                ..
            } = scope.refresh();
            all.loaded.extend(loaded);
            all.retired.extend(retired);
            all.skipped.extend(skipped);
            all.refused.extend(refused);
            all.notes.extend(notes);
        }
        all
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
