// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The host's side of a kind: a provider's table as the trait (`Remote`),
//! an offer a chooser picks from, and an instance the host owns.

use super::*;
use crate::library::raw::DestroyFn;
use crate::schema::read::SchemaRef;
use crate::schema::validate::validate_map;

/// A kind's table, validated, ready to call through.
///
/// Implements the kind's trait (the macro writes that impl), so a
/// consumer holds it as `dyn Trait`. `Clone`, `Send`, `Sync` and
/// `'static`: one taken from a registry holds a lease on its library, so
/// the table it calls is the registry's own copy and the library stays
/// registered or mapped, unloading refusing with `Busy`, until every
/// clone is dropped. A proxy cloned from an [`Instance`] also keeps the
/// built instance alive.
pub struct Remote<K: ?Sized> {
    pub(super) table: *const c_void,
    pub(super) size: usize,
    pub(super) ctx: *mut c_void,
    built: Option<Arc<Built>>,
    pub(super) hold: Hold,
    /// How many of the kind's generations the table declares, counting no
    /// further than this side's.
    generations: usize,
    kind: PhantomData<fn() -> K>,
}

impl<K: ?Sized> Clone for Remote<K> {
    fn clone(&self) -> Remote<K> {
        Remote {
            table: self.table,
            size: self.size,
            ctx: self.ctx,
            built: self.built.clone(),
            hold: self.hold.clone(),
            generations: self.generations,
            kind: PhantomData,
        }
    }
}

impl<K: ?Sized + Kind> core::fmt::Debug for Remote<K> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Remote")
            .field("kind", &K::NAME)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

// SAFETY: the table is the lease's copy, never written, and `ctx` and the
// code the table names stay mapped while the lease is held; the kind's
// trait names `Send + Sync`, which the shims uphold by calling a `&self`
// method. Unbounded in `K` so the impl holds for `dyn Trait + 'a` at
// every `'a`, which a future needs; every constructor requires `K:
// Kind`, so no value exists for any other `K`.
unsafe impl<K: ?Sized> Send for Remote<K> {}
// SAFETY: as above.
unsafe impl<K: ?Sized> Sync for Remote<K> {}

impl<K: ?Sized + Kind> Remote<K> {
    /// Validates a table from anywhere: a C host passing one in, a plugin
    /// system that is not guatiao.
    ///
    /// The one door that accepts a `floor_hash` of `0`, because the
    /// caller states the promise a header would have carried.
    ///
    /// # Safety
    ///
    /// `table` is null, or addresses `size` readable bytes that are a
    /// table for the kind named [`K::NAME`](Kind::NAME), laid out as its
    /// `Vtable`, that stay valid for the life of the process; `ctx` is
    /// what the table's slots expect. For an object kind, the caller also
    /// keeps the borrow rules a `Remote` cannot, being `Clone` and `Sync`:
    /// no method runs through one copy while a `&mut self` method runs
    /// through another, and `&self` methods run on two threads at once
    /// only for a kind whose trait names `Sync`.
    pub unsafe fn from_raw(
        table: *const c_void,
        size: usize,
        ctx: *mut c_void,
    ) -> Result<Remote<K>, KindMismatch> {
        // SAFETY: forwarded.
        unsafe { Remote::validate(table, size, ctx, true) }
    }

    /// A provider's per-kind table for `K`, validated. `NoTable` when the
    /// provider declares none for this kind; `ObjectKind` for an object
    /// kind, which no provider serves whatever its descriptor claims.
    pub(crate) fn from_view(view: &ProviderView) -> Result<Remote<K>, KindMismatch> {
        let remote = Remote::unheld(view)?;
        Ok(Remote {
            hold: view.hold.clone(),
            ..remote
        })
    }

    /// [`from_view`](Remote::from_view) holding nothing: for a handle that
    /// keeps `view` beside it, whose lease covers both.
    pub(crate) fn unheld(view: &ProviderView) -> Result<Remote<K>, KindMismatch> {
        if K::OBJECT {
            return Err(KindMismatch::ObjectKind);
        }
        let (table, size) = view
            .tables
            .iter()
            .find(|(kind, _, _)| *kind == K::NAME)
            .map(|&(_, table, size)| (table, size))
            .ok_or(KindMismatch::NoTable)?;
        // SAFETY: the view was read from a descriptor under its guards,
        // the library declared this table as K::NAME's, and the view's
        // lease, which the caller keeps or shares, keeps the copy.
        let remote = unsafe { Remote::validate(table, size, view.ctx, false) }?;
        no_slot_is_data(
            K::NAME,
            view.not_code(K::NAME),
            remote.size,
            K::SIZE,
            K::GENERATIONS,
        )?;
        Ok(remote)
    }

    /// The one validation every door runs.
    ///
    /// # Safety
    ///
    /// As [`Remote::from_raw`].
    pub(super) unsafe fn validate(
        table: *const c_void,
        size: usize,
        ctx: *mut c_void,
        allow_unchecked: bool,
    ) -> Result<Remote<K>, KindMismatch> {
        if table.is_null() {
            return Err(KindMismatch::NoTable);
        }
        if !(table as usize).is_multiple_of(align_of::<K::Vtable>()) {
            return Err(KindMismatch::Misaligned);
        }
        if size < size_of::<KindHeader>() {
            return Err(KindMismatch::BelowFloor {
                size,
                floor: K::FLOOR,
            });
        }
        // SAFETY: the header lies within `size` bytes, checked above.
        let header = unsafe { table.cast::<KindHeader>().read_unaligned() };
        // The table's own size and the descriptor's: the smaller is what
        // both sides declare, and it covers every slot or is refused.
        let size = size.min(header.struct_size as usize);
        if size < K::FLOOR {
            return Err(KindMismatch::BelowFloor {
                size,
                floor: K::FLOOR,
            });
        }
        let found = header.floor_hash;
        let unchecked = found == 0 && allow_unchecked;
        if found != K::FLOOR_HASH && !unchecked {
            return Err(KindMismatch::HashMismatch {
                expected: K::FLOOR_HASH,
                found,
            });
        }
        // SAFETY: `size` readable bytes, at least the floor, checked above.
        let generations = unsafe {
            generations_declared(
                table,
                size,
                K::NAME,
                K::FLOOR,
                K::SIZE,
                K::GENERATIONS,
                unchecked,
            )
        }?;
        for &(name, end) in K::REQUIRED {
            if end > size || end < size_of::<*const c_void>() {
                return Err(KindMismatch::BelowFloor {
                    size,
                    floor: K::FLOOR,
                });
            }
            // SAFETY: the slot lies within `size` bytes; a slot is one
            // pointer wide.
            let slot = unsafe {
                table
                    .cast::<u8>()
                    .add(end - size_of::<*const c_void>())
                    .cast::<*const c_void>()
                    .read_unaligned()
            };
            if slot.is_null() {
                return Err(KindMismatch::NullRequiredSlot(name));
            }
        }
        Ok(Remote {
            // A foreign library's table, with its slots made callable here.
            table: crate::library::raw::host_table(table, size)
                .map_err(|limit| KindMismatch::TableCopies { limit })?,
            size,
            ctx,
            built: None,
            hold: Hold::None,
            generations,
            kind: PhantomData,
        })
    }

    /// The context every slot receives.
    pub fn ctx(&self) -> *mut c_void {
        self.ctx
    }

    /// The table, for a caller that speaks C: the registry's copy for one
    /// taken from a registry, valid while this proxy or a clone lives.
    pub fn table(&self) -> *const c_void {
        self.table
    }

    /// The table's size as validated: the smaller of what the library
    /// declared on the table and on the descriptor, at least the kind's
    /// generation 0, and where one of its generations ends.
    pub fn size(&self) -> usize {
        self.size
    }

    /// How many of the kind's generations the other side declares: 1 for a
    /// table of the kind as it was born, `n + 1` for one whose generation
    /// `n` is the last it offers. Counts no further than this side's own,
    /// so a table newer than this side's kind answers as many as this side
    /// knows. A generation whose word is 0 and whose slots are null is not
    /// declared.
    ///
    /// Tells a table built before a slot's generation (fewer than that
    /// generation) from one that declares the generation and leaves the
    /// slot null: either way the kind's `has_slot` answers no.
    pub fn generations(&self) -> usize {
        self.generations
    }

    /// The kind's trait over this proxy.
    pub fn as_dyn(&self) -> &K {
        K::as_dyn(self)
    }

    /// One slot: `None` when the provider left it null, or when the table
    /// ends before it, built when the kind had fewer generations.
    ///
    /// # Safety
    ///
    /// `F` is the function-pointer type of the slot at `offset` in
    /// [`K::Vtable`](Kind::Vtable).
    #[doc(hidden)]
    pub unsafe fn slot<F: Copy>(&self, offset: usize) -> Option<F> {
        if offset + size_of::<*const c_void>() > self.size {
            return None;
        }
        // SAFETY: the caller states `F` is the slot's type, and the slot
        // lies within the table's validated size, checked above.
        unsafe {
            self.table
                .cast::<u8>()
                .add(offset)
                .cast::<Option<F>>()
                .read_unaligned()
        }
    }

    /// Whether the slot at `offset` in [`K::Vtable`](Kind::Vtable) is
    /// offered: inside the table, and not null. What the kind's `has_slot`
    /// answers through a proxy.
    #[doc(hidden)]
    pub fn offers(&self, offset: usize) -> bool {
        // SAFETY: any slot is a nullable function pointer, which is all
        // that is asked of it here.
        unsafe { self.slot::<unsafe extern "C" fn()>(offset) }.is_some()
    }
}

/// Refuses a table one of whose words that are not the library's code
/// (`not_code`, as the loader found them) lies where the kind has a slot:
/// within the `size` read of it and the `whole` table this side knows,
/// and not one of its generations' `words`. What lies past `whole` is
/// never read.
pub(crate) fn no_slot_is_data(
    kind: &str,
    not_code: &[usize],
    size: usize,
    whole: usize,
    words: &[(usize, u32)],
) -> Result<(), KindMismatch> {
    let end = size.min(whole);
    match not_code
        .iter()
        .find(|&&at| at + size_of::<usize>() <= end && !words.iter().any(|&(word, _)| word == at))
    {
        Some(&at) => Err(KindMismatch::NotCode {
            kind: kind.into(),
            at,
        }),
        None => Ok(()),
    }
}

/// What a table declares of the generations a kind grew, checked: how
/// many generations it declares, counting no further than `words`, which
/// are this side's (where each later generation's hash word sits, and the
/// hash), `floor` being where generation 0 ends and `whole` the table this
/// side knows.
///
/// A size ending inside a generation, a word holding another hash, or a
/// word of 0 beside a filled slot is refused; a word of 0 with every slot
/// of its generation null is a generation not offered. Nothing past
/// `whole` is read. With `unchecked` (a header naming no hash, which only
/// `Remote::from_raw` accepts) a word of 0 offers its generation.
///
/// # Safety
///
/// `table` addresses `size` readable bytes, and `size` is at least `floor`.
pub(crate) unsafe fn generations_declared(
    table: *const c_void,
    size: usize,
    kind: &str,
    floor: usize,
    whole: usize,
    words: &[(usize, u32)],
    unchecked: bool,
) -> Result<usize, KindMismatch> {
    let word = size_of::<usize>();
    let read = |at: usize| {
        // SAFETY: `at` is a word inside `size` bytes, checked by each
        // caller below.
        unsafe { table.cast::<u8>().add(at).cast::<usize>().read_unaligned() }
    };
    if words.is_empty() {
        // A kind that never grew: nothing to read, and nothing allocated,
        // which a table lent for one call relies on.
        return Ok(1);
    }
    // Where each generation ends: 0 at the first word, the last at `whole`.
    let end_of = |generation: usize| match words.get(generation) {
        Some(&(at, _)) => at,
        None => whole,
    };
    if size < whole && size != floor && !(1..=words.len()).any(|g| end_of(g) == size) {
        let ends = core::iter::once(floor)
            .chain((1..=words.len()).map(end_of))
            .collect();
        return Err(KindMismatch::GenerationSize { size, ends });
    }
    let mut declared = 1;
    for (i, &(at, hash)) in words.iter().enumerate() {
        let generation = i + 1;
        let end = end_of(generation);
        if size < end {
            break;
        }
        let found = read(at);
        if found == hash as usize || (unchecked && found == 0) {
            declared = generation + 1;
        } else if found != 0 {
            return Err(KindMismatch::GenerationHash {
                kind: kind.into(),
                generation,
                expected: hash,
                found,
            });
        } else if (at + word..end).step_by(word).any(|slot| read(slot) != 0) {
            return Err(KindMismatch::GenerationUnstated {
                kind: kind.into(),
                generation,
            });
        }
    }
    Ok(declared)
}

/// One provider that serves a kind, as the kind's trait plus what a
/// chooser needs to show.
///
/// **Every provider claiming the kind with a valid table is an offer,
/// unavailable ones included.** Ask [`available`](Offer::available) and
/// choose; nothing here picks.
///
/// **An offer is not always callable.** A provider built only from a
/// configuration has no default instance, so its `ctx` is null and its
/// methods could only fail; [`default_instance`](Offer::default_instance)
/// is `None` for it, and [`instantiate`](Offer::instantiate) is how it is
/// used.
pub struct Offer<K: ?Sized> {
    /// Holding nothing: `view` holds the lease for both, and a proxy
    /// handed out takes its share from there.
    remote: Remote<K>,
    view: ProviderView,
    key: Option<String>,
    library: Option<String>,
    version: String,
    priority: i32,
}

impl<K: ?Sized + Kind> core::fmt::Debug for Offer<K> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Offer")
            .field("kind", &K::NAME)
            .field("id", &self.view.id)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

impl<K: ?Sized + Kind> Offer<K> {
    /// An offer over `view`, whose table for `K` is `remote`, validated
    /// and holding nothing ([`Remote::unheld`]).
    pub(crate) fn new(
        remote: Remote<K>,
        view: ProviderView,
        key: Option<String>,
        library: Option<String>,
        version: String,
        priority: i32,
    ) -> Offer<K> {
        Offer {
            remote,
            view,
            key,
            library,
            version,
            priority,
        }
    }

    /// The proxy, holding the view's lease: what leaves the offer.
    fn held(remote: Remote<K>, hold: Hold) -> Remote<K> {
        Remote { hold, ..remote }
    }

    /// The provider's identifier.
    pub fn id(&self) -> &str {
        &self.view.id
    }

    /// A name to show a person, possibly empty.
    pub fn display_name(&self) -> &str {
        &self.view.display_name
    }

    /// Its version: its own, or its library's when it declared none.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The library offering it, when known: a registry knows, a host's
    /// services hand over the descriptor alone.
    pub fn library(&self) -> Option<&str> {
        self.library.as_deref()
    }

    /// What the registry filed it under, when it came from one.
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    /// What the host ranked it. Zero from a host's services.
    pub fn priority(&self) -> i32 {
        self.priority
    }

    /// Whatever else it declared.
    pub fn meta(&self) -> Option<&Map> {
        self.view.meta.as_ref()
    }

    /// The schema for its configuration, or `None`.
    pub fn config_schema(&self) -> Option<&Value> {
        self.view.config.as_ref()
    }

    /// Whether it can run here, and why not when it cannot. Asked live,
    /// never cached; the reason is borrowed while the offer lives.
    pub fn available(&self) -> Result<(), &str> {
        self.view.available()
    }

    /// Whether this offer can be called as it stands. See
    /// [`default_instance`](Offer::default_instance).
    fn callable(&self) -> bool {
        self.view.has_default_instance()
    }

    /// The provider's default instance, as the trait, or `None` for a
    /// provider built only from a configuration (`create` present, `ctx`
    /// null): call [`instantiate`](Offer::instantiate) for one of those. A
    /// provider with no `create` is its own instance, whatever `ctx` it
    /// declared, null included, as a stateless C table expects.
    pub fn default_instance(&self) -> Option<&K> {
        self.callable().then(|| K::as_dyn(&self.remote))
    }

    /// The validated proxy over the provider's own `ctx`, for a caller
    /// that speaks C or keeps the table; `None` exactly when
    /// [`default_instance`](Offer::default_instance) is, since a proxy
    /// over no instance could only fail.
    pub fn remote(&self) -> Option<Remote<K>> {
        self.callable()
            .then(|| Offer::held(self.remote.clone(), self.view.hold.clone()))
    }

    /// The descriptor as read.
    pub fn view(&self) -> &ProviderView {
        &self.view
    }

    /// How many of the kind's generations the provider's table declares.
    /// See [`Remote::generations`].
    pub fn generations(&self) -> usize {
        self.remote.generations()
    }

    /// The default instance, boxed, to store like any implementation;
    /// `None` as for [`default_instance`](Offer::default_instance).
    pub fn boxed(self) -> Option<Box<K>> {
        if !self.callable() {
            return None;
        }
        Some(K::boxed(Offer::held(self.remote, self.view.hold)))
    }

    /// The default instance, shared; `None` as for
    /// [`default_instance`](Offer::default_instance).
    pub fn shared(self) -> Option<Arc<K>> {
        if !self.callable() {
            return None;
        }
        Some(K::shared(Offer::held(self.remote, self.view.hold)))
    }
}

impl<K: ?Sized + Kind> Offer<K> {
    /// An instance of this provider built from `config`, as `K`.
    ///
    /// `config` is checked against [`config_schema`](Offer::config_schema)
    /// first, so a misspelled or ill-typed setting is
    /// [`InstantiateError::Invalid`] and the provider is never asked; a
    /// schema this build cannot read is not checked. The provider then
    /// decodes it and builds an instance whose address is the context
    /// every call on the returned [`Instance`] passes. A provider that
    /// builds no instances (`create` null) is
    /// [`InstantiateError::Refused`] with `GUATIAO_ERR_NULL` and a message
    /// saying so.
    pub fn instantiate(&self, config: &Value) -> Result<Instance<K>, InstantiateError> {
        Instance::build(&self.view, config)
    }

    /// Whether this provider builds instances from a configuration.
    pub fn builds_instances(&self) -> bool {
        self.view.create.is_some()
    }
}

/// One instance a provider built from a configuration, as the kind's trait.
///
/// [`sibling`](Self::sibling) calls the same instance as another kind.
/// The provider releases it after the last instance handle or owned proxy
/// over it is dropped. The macro implements the kind's `Send + Sync` trait,
/// so `Arc::new(instance)` can be stored as an `Arc<dyn Trait>`.
pub struct Instance<K: ?Sized> {
    remote: Remote<K>,
    view: Arc<ProviderView>,
}

impl<K: ?Sized + Kind> core::fmt::Debug for Instance<K> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Instance")
            .field("kind", &K::NAME)
            .finish_non_exhaustive()
    }
}

impl<K: ?Sized + Kind> Instance<K> {
    /// Builds through a provider's `create` slot, after validating its
    /// table for `K` and `config` against its schema, or says why not.
    pub(crate) fn build(
        view: &ProviderView,
        config: &Value,
    ) -> Result<Instance<K>, InstantiateError> {
        if view.create.is_none() {
            return Err(no_create().into());
        }
        // The table is validated first, so a provider whose table does not
        // fit `K` never builds an instance it would then have to destroy.
        let mut remote = Remote::<K>::from_view(view)
            .map_err(|why| ProviderError::new(Status::GUATIAO_ERR_WRONG_KIND, &why.to_string()))?;
        let built = Built::create(view, config)?;
        remote.ctx = built.ctx;
        remote.built = Some(Arc::new(built));
        Ok(Instance {
            remote,
            view: Arc::new(view.clone()),
        })
    }

    /// Call the same built instance as another kind `O` the provider serves.
    ///
    /// Checks `O`'s table as [`Offer::instantiate`] does, without building
    /// anything. Returns [`KindMismatch`] if the table is absent or invalid.
    /// Both handles share the instance and keep its library held until
    /// the last owner drops and the provider's `destroy` has run.
    pub fn sibling<O: ?Sized + Kind>(&self) -> Result<Instance<O>, KindMismatch> {
        let mut remote = Remote::<O>::from_view(&self.view)?;
        remote.ctx = self.remote.ctx;
        remote.built = self.remote.built.clone();
        Ok(Instance {
            remote,
            view: Arc::clone(&self.view),
        })
    }

    /// Borrow the proxy over this instance. Cloning it shares ownership
    /// of the built instance.
    pub fn remote(&self) -> &Remote<K> {
        &self.remote
    }

    /// The instance pointer, for a caller that speaks C.
    pub fn ctx(&self) -> *mut c_void {
        self.remote.ctx
    }
}

/// What a provider with no `create` answers an `instantiate`.
fn no_create() -> ProviderError {
    ProviderError::new(
        Status::GUATIAO_ERR_NULL,
        "this provider builds no instances; it is its one instance",
    )
}

/// A successful `create`, released through `destroy` while the library is held.
pub(super) struct Built {
    provider_ctx: *mut c_void,
    destroy: Option<DestroyFn>,
    pub(super) ctx: *mut c_void,
    _hold: Hold,
}

// SAFETY: the provider's instance can be called and released on any thread.
unsafe impl Send for Built {}
// SAFETY: as above.
unsafe impl Sync for Built {}

impl Built {
    /// Build an instance after checking `config` against the provider's schema.
    pub(super) fn create(view: &ProviderView, config: &Value) -> Result<Self, InstantiateError> {
        let Some(create) = view.create else {
            return Err(no_create().into());
        };
        if let Some(schema) = view.config.as_ref().and_then(SchemaRef::new) {
            validate_map(schema, config)?;
        }
        let mut ctx: *mut c_void = core::ptr::null_mut();
        let mut err = ProviderError::none();
        // SAFETY: the view holds the library and its slot; `config` is a
        // well-formed value and the out-slots are writable locals.
        let status = unsafe { create(view.ctx, config, &mut ctx, &mut err) };
        if status != Status::GUATIAO_OK {
            return Err(take_err(err, status).into());
        }
        if ctx.is_null() {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_NULL,
                "the provider answered OK and built nothing",
            )
            .into());
        }
        Ok(Self {
            provider_ctx: view.ctx,
            destroy: view.destroy,
            ctx,
            _hold: view.hold.clone(),
        })
    }
}

impl Drop for Built {
    fn drop(&mut self) {
        if let Some(destroy) = self.destroy {
            // SAFETY: the instance came from this provider's `create` and
            // is released once, here, while the hold keeps the library.
            unsafe { destroy(self.provider_ctx, self.ctx) };
        }
    }
}

impl<K: ?Sized + Kind> core::ops::Deref for Instance<K> {
    type Target = K;

    fn deref(&self) -> &K {
        K::as_dyn(&self.remote)
    }
}

impl<K: ?Sized + Kind> Offer<K> {
    /// An offer from a view alone, as a host's services hand one over:
    /// no registry key, no library id, no rank.
    pub(crate) fn from_view(view: ProviderView) -> Result<Offer<K>, KindMismatch> {
        let remote = Remote::unheld(&view)?;
        let version = view.version.clone().unwrap_or_default();
        Ok(Offer::new(remote, view, None, None, version, 0))
    }
}

impl ProviderInfo<'_> {
    /// This provider's table for `K`, validated, over its own `ctx`; `Ok(None)`
    /// for a provider built only from a configuration, as
    /// [`Provider::as_kind`](crate::library::Provider::as_kind).
    ///
    /// For a descriptor a library built itself; a host's services answer
    /// with views, and [`Host::offers`] is the door there.
    pub fn as_kind<K: ?Sized + Kind>(&self) -> Result<Option<Remote<K>>, KindMismatch> {
        let view = self
            .read()
            .map_err(|why| KindMismatch::Unreadable(why.to_string()))?;
        let remote = Remote::from_view(&view)?;
        Ok(view.has_default_instance().then_some(remote))
    }

    /// The same, as an offer carrying what a chooser needs.
    pub fn offer<K: ?Sized + Kind>(&self) -> Result<Offer<K>, KindMismatch> {
        let view = self
            .read()
            .map_err(|why| KindMismatch::Unreadable(why.to_string()))?;
        Offer::from_view(view)
    }

    /// An instance built from `config`, as `K`. See [`Offer::instantiate`].
    pub fn instantiate<K: ?Sized + Kind>(
        &self,
        config: &Value,
    ) -> Result<Instance<K>, InstantiateError> {
        let view = self.read().map_err(|why| {
            ProviderError::new(
                Status::GUATIAO_ERR_BAD_VALUE,
                &format!("the provider's descriptor is refused: {why}"),
            )
        })?;
        Instance::build(&view, config)
    }
}

impl Host {
    /// Every provider the host holds that serves `K` with a valid table,
    /// in the host's order, unavailable ones included.
    ///
    /// `Err` when the host offers no services or its registry is gone.
    pub fn offers<K: ?Sized + Kind>(&self) -> Result<Vec<Offer<K>>, Status> {
        Ok(self
            .list(K::NAME)?
            .into_iter()
            .filter_map(|view| Offer::from_view(view).ok())
            .collect())
    }

    /// Providers claiming `K` whose per-kind table failed validation,
    /// each with why — so a host can report them rather than lose them.
    /// One with no per-kind table is neither an offer nor a mismatch.
    pub fn mismatches<K: ?Sized + Kind>(
        &self,
    ) -> Result<Vec<(ProviderView, KindMismatch)>, Status> {
        Ok(self
            .list(K::NAME)?
            .into_iter()
            .filter_map(|view| match Remote::<K>::from_view(&view) {
                Ok(_) | Err(KindMismatch::NoTable) => None,
                Err(why) => Some((view, why)),
            })
            .collect())
    }

    /// One provider by the host's key, as `K`.
    ///
    /// `Ok(None)` when nothing answers to the key.
    pub fn offer<K: ?Sized + Kind>(
        &self,
        key: &str,
    ) -> Result<Option<Result<Offer<K>, KindMismatch>>, Status> {
        Ok(self.get(key)?.map(Offer::from_view))
    }
}
