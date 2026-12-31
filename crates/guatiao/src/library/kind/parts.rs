// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What a provider and a library are built from, by the derives or by
//! hand: the descriptors, and the storage they point into.

use super::*;
use crate::library::raw::{CreateFn, DestroyFn};

// --- what a derived provider and library build --------------------------

/// A type `#[derive(Provider)]` made a provider of.
pub trait ProviderDecl {
    /// The name of every kind this provider serves, so a library can
    /// declare them at compile time.
    const KINDS: &'static [&'static str];

    /// Builds this provider's descriptor, its tables and its configuration
    /// schema, once. `host` is what the library was loaded by; `alloc` is
    /// what the schema is built through.
    fn provider(host: Host, alloc: Alloc) -> Result<ProviderParts, ValueError>;

    /// How many instances and objects this provider has handed out and
    /// not seen destroyed, plus one once records have crossed a slot of a
    /// kind it serves or reaches. See [`Kind::live_objects`] and
    /// [`Kind::records_crossed`].
    #[doc(hidden)]
    fn live(_seen: &mut Vec<&'static str>) -> usize {
        0
    }
}

/// What [`Kind::describe`] is, for each kind a provider serves.
pub type Describe = fn(&mut Vec<&'static str>, &mut Vec<String>);

/// The document a provider carries in [`ProviderInfo::kind_descriptions`]:
/// `{"kinds":[...]}` holding what each of `kinds` describes,
/// in order, every kind once. Empty when nothing is described, as for a
/// kind implemented by hand.
///
/// ```
/// # use guatiao::library::Kind;
/// # use greeter_kind::Greeter;
/// let document = guatiao::library::kind::kind_document(&[<dyn Greeter as Kind>::describe]);
/// assert!(document.starts_with(r#"{"kinds":[{"name":"greeter""#));
/// ```
pub fn kind_document(kinds: &[Describe]) -> String {
    let mut seen = Vec::new();
    let mut described = Vec::new();
    for describe in kinds {
        describe(&mut seen, &mut described);
    }
    if described.is_empty() {
        return String::new();
    }
    let mut out = String::from(r#"{"kinds":["#);
    out.push_str(&described.join(","));
    out.push_str("]}");
    out
}

/// The names in `served` that the document `document` does not describe,
/// in the order given: the check a test runs so no kind a crate's
/// providers serve is left out of the document its crate commits.
///
/// `served` is [`ProviderDecl::KINDS`] of each provider type, or
/// [`Provider::kinds`](crate::library::Provider::kinds) of a loaded one.
/// An empty answer means every served kind is described.
///
/// # Errors
///
/// [`DescriptionError`] when `document` is not a kind description
/// document, as [`KindDescription::document_json`] refuses it.
///
/// ```
/// # use guatiao::library::Kind;
/// # use guatiao::library::kind::{kind_document, undescribed_kinds};
/// # use greeter_kind::Counter;
/// let document = kind_document(&[<dyn Counter as Kind>::describe]);
/// let missing = undescribed_kinds(&document, ["counter", "greeter"]).unwrap();
/// assert_eq!(missing, ["greeter"]);
/// ```
pub fn undescribed_kinds<S: AsRef<str>>(
    document: &str,
    served: impl IntoIterator<Item = S>,
) -> Result<Vec<String>, DescriptionError> {
    let described = KindDescription::document_json(document)?;
    Ok(served
        .into_iter()
        .filter(|name| described.iter().all(|kind| kind.name() != name.as_ref()))
        .map(|name| name.as_ref().to_string())
        .collect())
}

/// Everything one provider's descriptor points at, owned in one place so
/// the descriptor stays valid for as long as this does.
///
/// The owners are `String` and `Vec`, never `Box`: a `Box` is retagged as
/// unique every time this struct moves, which under Stacked Borrows
/// invalidates the pointers `info` holds into it. `config` is a `Vec` of
/// at most one value for that reason.
#[derive(Debug)]
pub struct ProviderParts {
    #[allow(dead_code)]
    id: String,
    #[allow(dead_code)]
    name: String,
    #[allow(dead_code)]
    version: String,
    /// Every kind name `kinds` and `tables` view, owned.
    #[allow(dead_code)]
    names: Vec<String>,
    #[allow(dead_code)]
    kinds: Vec<Str<'static>>,
    #[allow(dead_code)]
    tables: Vec<KindTable<'static>>,
    #[allow(dead_code)]
    config: Vec<Value>,
    #[allow(dead_code)]
    meta: Vec<Map>,
    #[allow(dead_code)]
    kind_descriptions: String,
    #[allow(dead_code)]
    kept: Kept,
    info: ProviderInfo<'static>,
}

/// What a provider's descriptor points into without being described by
/// it: tables built at run time, an engine's handles. Freed with the parts.
#[derive(Default)]
struct Kept(Vec<Box<dyn core::any::Any + Send + Sync>>);

// Nothing reads what is kept: a panic cannot observe it half-changed.
impl core::panic::UnwindSafe for Kept {}
impl core::panic::RefUnwindSafe for Kept {}

impl core::fmt::Debug for Kept {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Kept({})", self.0.len())
    }
}

// SAFETY: built once and never written; every pointer in `info` addresses
// this struct's own heap storage, a `static`, or an instance `kept` owns
// or that lives for the process.
unsafe impl Send for ProviderParts {}
// SAFETY: as above.
unsafe impl Sync for ProviderParts {}

impl ProviderParts {
    /// A provider descriptor assembled by hand: the path for a provider
    /// written without `#[derive(Provider)]`, a C table offered from Rust,
    /// or a host's own adapter. Every slot defaults to absent, so a slot
    /// appended to the envelope later leaves a hand-built provider
    /// compiling and correct.
    pub fn builder(id: &str) -> ProviderPartsBuilder {
        ProviderPartsBuilder {
            id: id.into(),
            name: String::new(),
            version: String::new(),
            kinds: Vec::new(),
            tables: Vec::new(),
            config: None,
            meta: None,
            ctx: core::ptr::null_mut(),
            available: None,
            create: None,
            destroy: None,
            kind_descriptions: String::new(),
            kept: Kept::default(),
            instance_kinds: None,
            instance_tables: None,
        }
    }

    /// The descriptor, pointing into this.
    pub fn info(&self) -> &ProviderInfo<'_> {
        &self.info
    }
}

/// One provider's descriptor, assembled field by field. See
/// [`ProviderParts::builder`].
///
/// What it is given by hand is the builder's contract, as a descriptor's
/// fields are its producer's: each table is one for the kind it names,
/// built for what `ctx` points at; `available`, `create` and `destroy`
/// expect that `ctx`; an instance `create` writes is what each table
/// expects as its `ctx`; and `ctx` and every table live for the process,
/// as a `static` or a leaked instance does, or are kept with
/// [`keep`](Self::keep). [`instance`](Self::instance) does this for a
/// Rust value the program already holds: it keeps the `Arc` and names
/// each kind's table for that type. A registry checks what can be checked
/// where the descriptor enters.
#[derive(Debug)]
#[must_use = "a builder does nothing until it is built"]
pub struct ProviderPartsBuilder {
    id: String,
    name: String,
    version: String,
    kinds: Vec<String>,
    /// Each table's kind, address and size.
    tables: Vec<(String, *const c_void, u32)>,
    config: Option<Value>,
    meta: Option<Map>,
    ctx: *mut c_void,
    available: Option<unsafe extern "C" fn(ctx: *mut c_void, reason: *mut Str) -> bool>,
    create: Option<CreateFn>,
    destroy: Option<DestroyFn>,
    kind_descriptions: String,
    kept: Kept,
    /// Where the kind names an earlier [`instance`](Self::instance)
    /// appended sit (`start`, `count`), so a later one replaces them.
    instance_kinds: Option<(usize, usize)>,
    /// The same, for the tables that call added.
    instance_tables: Option<(usize, usize)>,
}

impl ProviderPartsBuilder {
    /// A name to show a person. Empty by default.
    pub fn name(mut self, name: &str) -> Self {
        self.name = name.into();
        self
    }

    /// The provider's own version; empty, the default, means its
    /// library's.
    pub fn version(mut self, version: &str) -> Self {
        self.version = version.into();
        self
    }

    /// Kinds it serves, appended to any given before. The names are
    /// copied.
    pub fn kinds(mut self, kinds: &[&str]) -> Self {
        self.kinds.extend(kinds.iter().map(|k| String::from(*k)));
        self
    }

    /// One kind's function table. See [`KindTable::new`]. Its kind name is
    /// copied; the table itself must live as the builder's contract says.
    pub fn table(mut self, table: KindTable<'_>) -> Self {
        let kind = core::str::from_utf8(<&[u8]>::from(table.kind)).unwrap_or_default();
        self.tables
            .push((String::from(kind), table.vtable, table.vtable_size));
        self
    }

    /// The schema of the configuration an instance is built from.
    pub fn config(mut self, schema: Value) -> Self {
        self.config = Some(schema);
        self
    }

    /// Whatever else it declares, as a map a host reads: `notices`, or a
    /// form under `form`. Absent by default.
    pub fn meta(mut self, meta: Map) -> Self {
        self.meta = Some(meta);
        self
    }

    /// What every slot and table is called with: the provider's default
    /// instance. Null by default, for a provider that only builds
    /// instances (with [`create`](ProviderPartsBuilder::create)).
    pub fn ctx(mut self, ctx: *mut c_void) -> Self {
        self.ctx = ctx;
        self
    }

    /// The runtime-availability slot. See [`ProviderInfo::available`].
    pub fn available(
        mut self,
        slot: unsafe extern "C" fn(ctx: *mut c_void, reason: *mut Str) -> bool,
    ) -> Self {
        self.available = Some(slot);
        self
    }

    /// The slot that builds an instance from a configuration. See
    /// [`ProviderInfo::create`].
    pub fn create(mut self, slot: CreateFn) -> Self {
        self.create = Some(slot);
        self
    }

    /// The slot that releases an instance `create` built. See
    /// [`ProviderInfo::destroy`].
    pub fn destroy(mut self, slot: DestroyFn) -> Self {
        self.destroy = Some(slot);
        self
    }

    /// The provider's default instance, and the kinds `kinds` names it as.
    ///
    /// Each kind's name is added to [`kinds`](Self::kinds), its table for
    /// `T` to the tables, and its description to the kind description
    /// document, the same document `#[derive(Provider)]` writes
    /// ([`kind_document`]); a [`kind_descriptions`](Self::kind_descriptions)
    /// given afterwards replaces that document. [`create`](Self::create)
    /// and [`destroy`](Self::destroy) stay as given: this instance is the
    /// default one, and those slots build and release others. The parts
    /// keep `instance` and the tables, and a registry holds the parts
    /// while a handle into the provider lives.
    ///
    /// A later call replaces that instance and the kinds named with it;
    /// the parts keep the replaced `Arc` too.
    ///
    /// A type that does not implement the kind's trait does not compile,
    /// and neither does an object kind: its table reads an [`ObjectCell`],
    /// not this instance.
    ///
    /// ```
    /// extern crate alloc;
    /// use alloc::sync::Arc;
    /// use greeter_kind::Counter;
    /// use guatiao::library::kind::ProviderParts;
    ///
    /// struct N(i64);
    /// impl Counter for N {
    ///     fn count(&self) -> i64 {
    ///         self.0
    ///     }
    /// }
    /// let _parts = ProviderParts::builder("n")
    ///     .instance(Arc::new(N(1)), |i| i.serves::<dyn Counter>())
    ///     .build();
    /// ```
    ///
    /// ```compile_fail
    /// extern crate alloc;
    /// use alloc::sync::Arc;
    /// use greeter_kind::Counter;
    /// use guatiao::library::kind::ProviderParts;
    /// let _parts = ProviderParts::builder("n")
    ///     .instance(Arc::new(7u8), |i| i.serves::<dyn Counter>());
    /// ```
    ///
    /// ```compile_fail
    /// extern crate alloc;
    /// use alloc::sync::Arc;
    /// use greeter_kind::Conversation;
    /// use guatiao::library::ProviderError;
    /// use guatiao::library::kind::ProviderParts;
    /// struct Talk;
    /// impl Conversation for Talk {
    ///     fn say(&mut self, _: &str) -> Result<(), ProviderError> {
    ///         Ok(())
    ///     }
    ///     fn read(&mut self, _: &mut [u8]) -> i64 {
    ///         0
    ///     }
    ///     fn turns(&self) -> i64 {
    ///         0
    ///     }
    /// }
    /// let _parts = ProviderParts::builder("talk")
    ///     .instance(Arc::new(Talk), |i| i.serves::<dyn Conversation>());
    /// ```
    pub fn instance<T: Send + Sync + 'static>(
        mut self,
        instance: Arc<T>,
        kinds: impl FnOnce(InstanceKinds<T>) -> InstanceKinds<T>,
    ) -> Self {
        let chosen = kinds(InstanceKinds::new());
        let replaced = self.instance_kinds.is_some();
        self.clear_instance();
        let kinds_at = self.kinds.len();
        let tables_at = self.tables.len();
        self.kinds.extend(chosen.names);
        self.tables.extend(chosen.tables);
        self.instance_kinds = Some((kinds_at, self.kinds.len() - kinds_at));
        self.instance_tables = Some((tables_at, self.tables.len() - tables_at));
        if !chosen.describes.is_empty() || replaced {
            self.kind_descriptions = kind_document(&chosen.describes);
        }
        self.ctx = Arc::as_ptr(&instance).cast_mut().cast();
        self.kept.0.push(Box::new(instance));
        self.kept.0.push(Box::new(chosen.owned));
        self
    }

    /// Drops the kinds and tables an earlier [`instance`](Self::instance)
    /// appended. What was given by hand, before or after that call, stays.
    fn clear_instance(&mut self) {
        if let Some((start, count)) = self.instance_kinds.take() {
            self.kinds.drain(start..start + count);
        }
        if let Some((start, count)) = self.instance_tables.take() {
            self.tables.drain(start..start + count);
        }
    }

    /// The descriptions of the kinds it serves and the object kinds they
    /// reach, as one JSON document. See [`ProviderInfo::kind_descriptions`]
    /// and [`kind_document`]. Empty, the default, for none.
    pub fn kind_descriptions(mut self, document: String) -> Self {
        self.kind_descriptions = document;
        self
    }

    /// Keeps `owner` with the parts, dropped when they are: what a table
    /// or `ctx` given above points into and nothing else owns, such as a
    /// table built at run time. The registry holds the parts while any
    /// handle into the provider lives.
    pub fn keep(mut self, owner: impl core::any::Any + Send + Sync) -> Self {
        self.kept.0.push(Box::new(owner));
        self
    }

    /// Owns the parts and builds the descriptor over them.
    pub fn build(self) -> ProviderParts {
        let ProviderPartsBuilder {
            id,
            name,
            version,
            kinds,
            tables,
            config,
            meta,
            ctx,
            available,
            create,
            destroy,
            kind_descriptions,
            kept,
            instance_kinds: _,
            instance_tables: _,
        } = self;
        // The names first, never pushed to after: their heap text is what
        // the views below address.
        let names: Vec<String> = kinds
            .into_iter()
            .chain(tables.iter().map(|(k, _, _)| k.clone()))
            .collect();
        let served = names.len() - tables.len();
        // SAFETY (both maps): each string is kept, unchanged, in `names`.
        let kinds: Vec<Str<'static>> = names[..served]
            .iter()
            .map(|k| unsafe { crate::library::raw::view_of_owned(k) })
            .collect();
        let tables: Vec<KindTable<'static>> = tables
            .iter()
            .zip(&names[served..])
            .map(|(&(_, vtable, size), k)| KindTable {
                kind: unsafe { crate::library::raw::view_of_owned(k) },
                ..KindTable::new("", vtable, size as usize)
            })
            .collect();
        let config: Vec<Value> = config.into_iter().collect();
        let meta: Vec<Map> = meta.into_iter().collect();
        // The heap storage does not move when the struct does.
        let info = ProviderInfo {
            struct_size: size_of::<ProviderInfo>() as u32,
            vtable_size: 0,
            kinds: crate::library::desc::Kinds {
                ptr: kinds.as_ptr(),
                len: kinds.len(),
            },
            // SAFETY: the strings are kept beside `info`, below.
            id: unsafe { crate::library::raw::view_of_owned(&id) },
            // SAFETY: as `id`.
            display_name: unsafe { crate::library::raw::view_of_owned(&name) },
            config: config
                .first()
                .map_or(core::ptr::null(), |v| v as *const Value),
            vtable: core::ptr::null(),
            ctx,
            meta: crate::value::types::MaybeNull::from_ptr(
                meta.first().map_or(core::ptr::null(), |m| m as *const Map),
            ),
            // SAFETY: as `id`.
            version: unsafe { crate::library::raw::view_of_owned(&version) },
            available,
            tables: KindTables {
                ptr: tables.as_ptr(),
                len: tables.len(),
                stride: size_of::<KindTable>(),
            },
            create,
            destroy,
            // SAFETY: as `id`.
            kind_descriptions: unsafe { crate::library::raw::view_of_owned(&kind_descriptions) },
        };
        ProviderParts {
            id,
            name,
            version,
            names,
            kinds,
            tables,
            config,
            meta,
            kind_descriptions,
            kept,
            info,
        }
    }
}

/// Everything a library's descriptor points at, owned as
/// [`ProviderParts`] owns its own and for the same reason.
#[derive(Debug)]
pub struct LibraryParts {
    #[allow(dead_code)]
    id: String,
    #[allow(dead_code)]
    version: String,
    #[allow(dead_code)]
    providers: Vec<ProviderParts>,
    #[allow(dead_code)]
    infos: Vec<ProviderInfo<'static>>,
    info: LibraryInfo<'static>,
}

// SAFETY: as `ProviderParts`.
unsafe impl Send for LibraryParts {}
// SAFETY: as above.
unsafe impl Sync for LibraryParts {}

impl LibraryParts {
    /// Owns the providers and builds the library descriptor over them.
    pub fn new(id: &str, version: &str, providers: Vec<ProviderParts>) -> LibraryParts {
        let id = String::from(id);
        let version = String::from(version);
        let infos: Vec<ProviderInfo<'static>> = providers.iter().map(|p| p.info).collect();
        let info = LibraryInfo {
            struct_size: size_of::<LibraryInfo>() as u32,
            abi_version: crate::library::desc::ABI_VERSION,
            // SAFETY: the strings are kept beside `info`, below.
            id: unsafe { crate::library::raw::view_of_owned(&id) },
            version: unsafe { crate::library::raw::view_of_owned(&version) },
            providers: crate::library::desc::Providers {
                ptr: infos.as_ptr(),
                len: infos.len(),
                stride: size_of::<ProviderInfo>(),
            },
            meta: crate::value::types::MaybeNull::null(),
            unload: None,
        };
        LibraryParts {
            id,
            version,
            providers,
            infos,
            info,
        }
    }

    /// The library's say in being unmapped. See [`LibraryInfo::unload`].
    pub fn unloading(mut self, unload: Option<unsafe extern "C" fn() -> Status>) -> LibraryParts {
        self.info.unload = unload;
        self
    }

    /// The descriptor, pointing into this.
    pub fn info(&self) -> &LibraryInfo<'_> {
        &self.info
    }
}

/// FNV-1a over a string, at compile time: the function the kind macro
/// computes each table's hash with, as a literal. The two are pinned
/// against each other by test.
#[doc(hidden)]
pub const fn fnv1a(s: &str) -> u32 {
    let bytes = s.as_bytes();
    let mut hash = 0x811c_9dc5u32;
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u32;
        hash = hash.wrapping_mul(0x0100_0193);
        i += 1;
    }
    hash
}

/// The table a provider kind's attribute builds for one implementation.
///
/// `#[guatiao::kind]` implements it on the kind's `Vtable` for every `T`
/// that implements the kind's trait. An object kind does not: its slots
/// read an [`ObjectCell`], which [`TableFor`] names, and a provider
/// kind's slots read a `&T`. The two are different traits so a cell
/// cannot be built from a provider table.
///
/// # Safety
///
/// [`TABLE`](Serves::TABLE) is [`Self::Kind`](Serves::Kind)'s table for
/// `T`. Every slot reads its `ctx` as a `&T`.
#[doc(hidden)]
pub unsafe trait Serves<T>: Sized + Send + Sync + 'static {
    /// The kind this is the table of.
    type Kind: ?Sized + Kind<Vtable = Self>;
    /// The table for `T`.
    const TABLE: Self;
}

/// The kinds named for [`ProviderPartsBuilder::instance`]. Each
/// [`serves`](Self::serves) adds one the instance implements.
#[must_use = "return it from the closure passed to instance"]
#[derive(Debug)]
pub struct InstanceKinds<T> {
    names: Vec<String>,
    tables: Vec<(String, *const c_void, u32)>,
    describes: Vec<Describe>,
    /// What `tables` point into, kept by the parts.
    owned: Vec<Arc<dyn core::any::Any + Send + Sync>>,
    _ty: PhantomData<fn() -> T>,
}

impl<T: Send + Sync + 'static> InstanceKinds<T> {
    fn new() -> Self {
        Self {
            names: Vec::new(),
            tables: Vec::new(),
            describes: Vec::new(),
            owned: Vec::new(),
            _ty: PhantomData,
        }
    }

    /// `T` serves `K`. `K`'s name, its table for `T` and its description
    /// go on the provider.
    ///
    /// The table is the kind attribute's own for `T`, the one
    /// `#[derive(Provider)]` builds.
    pub fn serves<K>(mut self) -> Self
    where
        K: ?Sized + Kind,
        K::Vtable: Serves<T, Kind = K>,
    {
        // On the heap: a table of a generic type cannot be a `static`.
        let table = Arc::new(<K::Vtable as Serves<T>>::TABLE);
        self.names.push(String::from(K::NAME));
        self.tables.push((
            String::from(K::NAME),
            Arc::as_ptr(&table).cast(),
            size_of::<K::Vtable>() as u32,
        ));
        self.owned.push(table);
        self.describes.push(K::describe);
        self
    }
}
