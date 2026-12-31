/// Which slots of `Pages` an implementation offers: a supertrait of `Pages`.
///
/// An implementation answering every slot itself writes `impl PagesOffers for
/// Mine {}`, keeping the provided `has_slot`. One passing calls on to another
/// implements `PagesWrapper` in place of `Pages`, which implements this.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not say which slots of `Pages` it offers",
    label = "does not say which slots of `Pages` it offers",
    note = "one that answers by itself writes `impl PagesOffers for {Self} {{}}`; one that passes calls on to another `Pages` implements `PagesWrapper` in place of `Pages`"
)]
pub trait PagesOffers {
    /// Whether the other side offers `slot`. Through a table, whether
    /// it fills the slot: a table built before the slot's generation,
    /// or one leaving an optional slot null, does not, and calling the
    /// method then runs its default body. An implementation in this
    /// program answers `true`.
    ///
    /// Ask before calling a slot whose absence the caller must tell
    /// from its answer.
    fn has_slot(&self, slot: PagesSlot) -> bool {
        let _ = slot;
        true
    }
}
pub trait Pages: PagesOffers + Send + Sync {
    fn page(&self, at: u64) -> Result<Value, ProviderError>;
    fn count(&self) -> u64 {
        0
    }
    fn fresh_page(&self, mut at: u64) -> Result<Value, ProviderError> {
        at += 0;
        self.page(at)
    }
    /// `page`, its answer built through `alloc`.
    ///
    /// What a call through the kind's table runs, naming the
    /// allocator the caller wants the answer in. Build the answer
    /// there, with the `_in` forms, and it crosses without a copy.
    /// The default answers the method itself, which the caller
    /// then copies into `alloc`.
    #[allow(unused_variables)]
    fn page_in(&self, at: u64, alloc: ::guatiao::Alloc) -> Result<Value, ProviderError> {
        self.page(at)
    }
    /// `fresh_page`, its answer built through `alloc`.
    ///
    /// What a call through the kind's table runs, naming the
    /// allocator the caller wants the answer in. Build the answer
    /// there, with the `_in` forms, and it crosses without a copy.
    /// The default answers the method itself, which the caller
    /// then copies into `alloc`.
    #[allow(unused_variables)]
    fn fresh_page_in(
        &self,
        at: u64,
        alloc: ::guatiao::Alloc,
    ) -> Result<Value, ProviderError> {
        self.fresh_page(at)
    }
}
/// A slot of the kind `pages`, as `PagesOffers::has_slot` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PagesSlot {
    /// `page`.
    Page,
    /// `count`.
    Count,
    /// `fresh_page`, of generation 1.
    FreshPage,
}
impl PagesSlot {
    /// The slot's name, as the kind's description and header spell it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Count => "count",
            Self::FreshPage => "fresh_page",
        }
    }
    /// The generation the slot came in: 0 for one the kind was born
    /// with.
    pub const fn since(self) -> u32 {
        match self {
            Self::Page => 0u32,
            Self::Count => 0u32,
            Self::FreshPage => 1u32,
        }
    }
}
/// What the word starting generation 1 of `pages` holds in a
/// table that offers it: FNV-1a over the shape and every slot up to
/// that generation's last.
pub const PAGES_GENERATION_1: u32 = 2165534234;
/// The kind's function table: a header, then one slot per method,
/// in declaration order.
///
/// A slot answering a value, a map or a list finds its out
/// slot holding a carrier, which owns nothing: an empty map
/// or list, or an ABSENT value, whose `alloc` (the map
/// arm's, for a value) names the allocator the caller wants
/// the answer in, or is null. Build the answer through it
/// and the caller keeps it as it is; built anywhere else,
/// the caller copies it. Either way, write the answer over
/// the carrier without freeing it.
#[repr(C)]
#[doc(hidden)]
#[allow(non_snake_case)]
pub struct PagesVtable {
    pub header: ::guatiao::library::KindHeader,
    pub page: ::core::option::Option<
        unsafe extern "C" fn(
            ctx: *mut ::core::ffi::c_void,
            at: u64,
            out: *mut ::guatiao::Value,
            err: *mut ::guatiao::library::ProviderError,
        ) -> ::guatiao::Status,
    >,
    pub count: ::core::option::Option<
        unsafe extern "C" fn(
            ctx: *mut ::core::ffi::c_void,
            out: *mut u64,
        ) -> ::guatiao::Status,
    >,
    /// Generation 1 starts here: `PAGES_GENERATION_1` in a table that offers it,
    /// else 0 with every slot of the generation null. In C, fill the
    /// table with designated initialisers, `.pages_generation_1 = PAGES_GENERATION_1`,
    /// so a table naming neither this word nor the slots after it
    /// leaves them zero, and no slot shifts.
    pub pages_generation_1: ::guatiao::library::kind::GenerationWord,
    pub fresh_page: ::core::option::Option<
        unsafe extern "C" fn(
            ctx: *mut ::core::ffi::c_void,
            at: u64,
            out: *mut ::guatiao::Value,
            err: *mut ::guatiao::library::ProviderError,
        ) -> ::guatiao::Status,
    >,
}
#[allow(non_snake_case, clippy::missing_safety_doc)]
impl PagesVtable {
    /// The table for one implementation of the kind.
    #[doc(hidden)]
    pub const fn of<__T: Pages>() -> Self {
        Self {
            header: ::guatiao::library::KindHeader::new(
                ::core::mem::size_of::<Self>(),
                <dyn Pages as ::guatiao::library::Kind>::FLOOR_HASH,
            ),
            page: ::core::option::Option::Some(Self::__guatiao_shim_page::<__T>),
            count: ::core::option::Option::Some(Self::__guatiao_shim_count::<__T>),
            fresh_page: ::core::option::Option::Some(
                Self::__guatiao_shim_fresh_page::<__T>,
            ),
            pages_generation_1: PAGES_GENERATION_1
                as ::guatiao::library::kind::GenerationWord,
        }
    }
    /// The smallest table a reader accepts: every slot the kind was
    /// born with, generation 0.
    #[doc(hidden)]
    pub const fn floor() -> usize {
        ::core::mem::offset_of!(Self, pages_generation_1)
    }
    /// FNV-1a over the shape and the signature of every slot the
    /// kind was born with, as a literal, so a C header generator
    /// can render it: what a C implementation writes into the
    /// table's header.
    pub const FLOOR_HASH: u32 = 2720678307;
    /// The kind as data, compact JSON: its name, floor hash, and each
    /// slot in table order with its arguments and answer, as the
    /// header declares them, and whether it is required and fallible.
    /// What a binding loads instead of declaring the kind again.
    pub fn description() -> ::guatiao::__private::alloc::string::String {
        let mut out = ::guatiao::__private::alloc::string::String::new();
        out.push_str(
            "{\"name\":\"pages\",\"floor_hash\":2720678307,\"generations\":[2165534234],\"object\":false,\"slots\":[{\"name\":\"page\",\"required\":true,\"fallible\":true,\"args\":[{\"name\":\"at\",\"type\":\"u64\"}],\"answer\":{\"type\":\"value\"}},{\"name\":\"count\",\"required\":false,\"fallible\":false,\"args\":[],\"answer\":{\"type\":\"u64\"}},{\"name\":\"fresh_page\",\"required\":false,\"fallible\":true,\"since\":1,\"args\":[{\"name\":\"at\",\"type\":\"u64\"}],\"answer\":{\"type\":\"value\"}}]}",
        );
        out
    }
    /// # Safety
    ///
    /// Called through the table `of::<__T>()` built, with the `ctx`
    /// that table's provider declared: a `&__T`.
    #[doc(hidden)]
    pub unsafe extern "C" fn __guatiao_shim_page<__T: Pages>(
        __ctx: *mut ::core::ffi::c_void,
        at: u64,
        __out: *mut ::guatiao::Value,
        __err: *mut ::guatiao::library::ProviderError,
    ) -> ::guatiao::Status {
        ::guatiao::library::kind::catch(|| {
            let ::core::option::Option::Some(__this) = (unsafe {
                ::guatiao::library::kind::ctx_ref::<__T>(__ctx)
            }) else {
                return ::guatiao::Status::GUATIAO_ERR_NULL;
            };
            let __alloc = unsafe { ::guatiao::library::kind::return_alloc(__out) };
            match __this.page_in(at, __alloc) {
                ::core::result::Result::Ok(__answer) => {
                    match ::guatiao::library::kind::value_ret(__answer, __alloc) {
                        ::core::result::Result::Ok(__v) => {
                            unsafe { ::guatiao::library::kind::write_out(__out, __v) }
                        }
                        ::core::result::Result::Err(__e) => {
                            unsafe { ::guatiao::library::kind::write_err(__err, __e) }
                        }
                    }
                }
                ::core::result::Result::Err(__e) => {
                    unsafe { ::guatiao::library::kind::write_err(__err, __e) }
                }
            }
        })
    }
    /// # Safety
    ///
    /// Called through the table `of::<__T>()` built, with the `ctx`
    /// that table's provider declared: a `&__T`.
    #[doc(hidden)]
    pub unsafe extern "C" fn __guatiao_shim_count<__T: Pages>(
        __ctx: *mut ::core::ffi::c_void,
        __out: *mut u64,
    ) -> ::guatiao::Status {
        ::guatiao::library::kind::catch(|| {
            let ::core::option::Option::Some(__this) = (unsafe {
                ::guatiao::library::kind::ctx_ref::<__T>(__ctx)
            }) else {
                return ::guatiao::Status::GUATIAO_ERR_NULL;
            };
            unsafe { ::guatiao::library::kind::write_out(__out, __this.count()) }
        })
    }
    /// # Safety
    ///
    /// Called through the table `of::<__T>()` built, with the `ctx`
    /// that table's provider declared: a `&__T`.
    #[doc(hidden)]
    pub unsafe extern "C" fn __guatiao_shim_fresh_page<__T: Pages>(
        __ctx: *mut ::core::ffi::c_void,
        at: u64,
        __out: *mut ::guatiao::Value,
        __err: *mut ::guatiao::library::ProviderError,
    ) -> ::guatiao::Status {
        ::guatiao::library::kind::catch(|| {
            let ::core::option::Option::Some(__this) = (unsafe {
                ::guatiao::library::kind::ctx_ref::<__T>(__ctx)
            }) else {
                return ::guatiao::Status::GUATIAO_ERR_NULL;
            };
            let __alloc = unsafe { ::guatiao::library::kind::return_alloc(__out) };
            match __this.fresh_page_in(at, __alloc) {
                ::core::result::Result::Ok(__answer) => {
                    match ::guatiao::library::kind::value_ret(__answer, __alloc) {
                        ::core::result::Result::Ok(__v) => {
                            unsafe { ::guatiao::library::kind::write_out(__out, __v) }
                        }
                        ::core::result::Result::Err(__e) => {
                            unsafe { ::guatiao::library::kind::write_err(__err, __e) }
                        }
                    }
                }
                ::core::result::Result::Err(__e) => {
                    unsafe { ::guatiao::library::kind::write_err(__err, __e) }
                }
            }
        })
    }
}
impl ::guatiao::library::Kind for dyn Pages {
    const NAME: &'static str = "pages";
    type Vtable = PagesVtable;
    const FLOOR: usize = PagesVtable::floor();
    const GENERATIONS: &'static [(usize, u32)] = &[
        (::core::mem::offset_of!(PagesVtable, pages_generation_1), PAGES_GENERATION_1),
    ];
    const FLOOR_HASH: u32 = PagesVtable::FLOOR_HASH;
    const REQUIRED: &'static [(&'static str, usize)] = &[
        (
            "page",
            ::core::mem::offset_of!(PagesVtable, page) + ::core::mem::size_of::<usize>(),
        ),
    ];
    const OBJECT: bool = false;
    fn live_objects(
        seen: &mut ::guatiao::__private::alloc::vec::Vec<&'static str>,
    ) -> usize {
        if seen.contains(&"pages") {
            return 0;
        }
        seen.push("pages");
        0usize
    }
    fn describe(
        seen: &mut ::guatiao::__private::alloc::vec::Vec<&'static str>,
        out: &mut ::guatiao::__private::alloc::vec::Vec<
            ::guatiao::__private::alloc::string::String,
        >,
    ) {
        if seen.contains(&"pages") {
            return;
        }
        seen.push("pages");
        out.push(PagesVtable::description());
    }
    fn as_dyn(remote: &::guatiao::library::Remote<Self>) -> &Self {
        remote
    }
    fn as_dyn_mut(remote: &mut ::guatiao::library::Remote<Self>) -> &mut Self {
        remote
    }
    fn boxed(
        remote: ::guatiao::library::Remote<Self>,
    ) -> ::guatiao::__private::alloc::boxed::Box<Self> {
        ::guatiao::__private::alloc::boxed::Box::new(remote)
    }
    fn shared(
        remote: ::guatiao::library::Remote<Self>,
    ) -> ::guatiao::__private::alloc::sync::Arc<Self> {
        ::guatiao::__private::alloc::sync::Arc::new(remote)
    }
}
unsafe impl ::guatiao::library::kind::Lend for dyn Pages {}
unsafe impl<__T: Pages> ::guatiao::library::kind::Serves<__T> for PagesVtable {
    type Kind = dyn Pages;
    const TABLE: Self = Self::of::<__T>();
}
#[allow(non_snake_case, clippy::needless_question_mark, clippy::redundant_closure_call)]
impl Pages for ::guatiao::library::Remote<dyn Pages> {
    fn page_in(&self, at: u64, alloc: ::guatiao::Alloc) -> Result<Value, ProviderError> {
        let __alloc = alloc;
        let __f: unsafe extern "C" fn(
            ctx: *mut ::core::ffi::c_void,
            at: u64,
            out: *mut ::guatiao::Value,
            err: *mut ::guatiao::library::ProviderError,
        ) -> ::guatiao::Status = unsafe {
            self.slot(::core::mem::offset_of!(PagesVtable, page))
        }
            .expect("validated: a required slot is present and non-null");
        let __arg_at = at;
        let mut __out = <::guatiao::Value as ::guatiao::library::kind::Carrier>::carrier(
            __alloc,
        );
        let mut __err = ::guatiao::library::ProviderError::none();
        let __status = unsafe { __f(self.ctx(), __arg_at, &mut __out, &mut __err) };
        if __status != ::guatiao::Status::GUATIAO_OK {
            return ::core::result::Result::Err(
                ::guatiao::library::kind::take_err(__err, __status),
            );
        }
        ::core::result::Result::Ok(
            match ::guatiao::library::kind::value_ret(__out, __alloc) {
                ::core::result::Result::Ok(__v) => __v,
                ::core::result::Result::Err(__e) => {
                    return ::core::result::Result::Err(__e);
                }
            },
        )
    }
    fn page(&self, at: u64) -> Result<Value, ProviderError> {
        self.page_in(at, ::guatiao::Alloc::rust())
    }
    fn count(&self) -> u64 {
        match unsafe {
            self.slot::<
                    unsafe extern "C" fn(
                        ctx: *mut ::core::ffi::c_void,
                        out: *mut u64,
                    ) -> ::guatiao::Status,
                >(::core::mem::offset_of!(PagesVtable, count))
        } {
            ::core::option::Option::Some(__f) => {
                let mut __out: u64 = ::core::default::Default::default();
                let __status = unsafe { __f(self.ctx(), &mut __out) };
                if __status != ::guatiao::Status::GUATIAO_OK {
                    ::core::panic!(
                        "guatiao: the provider failed `{}`, which cannot fail: {}",
                        "count", ::core::format_args!("{:?}", __status)
                    );
                }
                __out
            }
            ::core::option::Option::None => 0,
        }
    }
    fn fresh_page_in(
        &self,
        at: u64,
        alloc: ::guatiao::Alloc,
    ) -> Result<Value, ProviderError> {
        let __alloc = alloc;
        match unsafe {
            self.slot::<
                    unsafe extern "C" fn(
                        ctx: *mut ::core::ffi::c_void,
                        at: u64,
                        out: *mut ::guatiao::Value,
                        err: *mut ::guatiao::library::ProviderError,
                    ) -> ::guatiao::Status,
                >(::core::mem::offset_of!(PagesVtable, fresh_page))
        } {
            ::core::option::Option::Some(__f) => {
                let __arg_at = at;
                let mut __out = <::guatiao::Value as ::guatiao::library::kind::Carrier>::carrier(
                    __alloc,
                );
                let mut __err = ::guatiao::library::ProviderError::none();
                let __status = unsafe {
                    __f(self.ctx(), __arg_at, &mut __out, &mut __err)
                };
                if __status != ::guatiao::Status::GUATIAO_OK {
                    return ::core::result::Result::Err(
                        ::guatiao::library::kind::take_err(__err, __status),
                    );
                }
                ::core::result::Result::Ok(
                    match ::guatiao::library::kind::value_ret(__out, __alloc) {
                        ::core::result::Result::Ok(__v) => __v,
                        ::core::result::Result::Err(__e) => {
                            return ::core::result::Result::Err(__e);
                        }
                    },
                )
            }
            ::core::option::Option::None => {
                let __out = (|| -> Result<Value, ProviderError> {
                    at += 0;
                    self.page(at)
                })();
                __out.and_then(|__v| ::guatiao::library::kind::value_ret(__v, __alloc))
            }
        }
    }
    fn fresh_page(&self, at: u64) -> Result<Value, ProviderError> {
        self.fresh_page_in(at, ::guatiao::Alloc::rust())
    }
}
impl PagesOffers for ::guatiao::library::Remote<dyn Pages> {
    fn has_slot(&self, slot: PagesSlot) -> bool {
        self.offers(
            match slot {
                PagesSlot::Page => ::core::mem::offset_of!(PagesVtable, page),
                PagesSlot::Count => ::core::mem::offset_of!(PagesVtable, count),
                PagesSlot::FreshPage => ::core::mem::offset_of!(PagesVtable, fresh_page),
            },
        )
    }
}
impl ::core::convert::From<::guatiao::library::Remote<dyn Pages>>
for ::guatiao::__private::alloc::boxed::Box<dyn Pages> {
    fn from(remote: ::guatiao::library::Remote<dyn Pages>) -> Self {
        ::guatiao::__private::alloc::boxed::Box::new(remote)
    }
}
impl Pages for ::guatiao::library::Instance<dyn Pages> {
    fn page(&self, at: u64) -> Result<Value, ProviderError> {
        (**self).page(at)
    }
    fn page_in(&self, at: u64, alloc: ::guatiao::Alloc) -> Result<Value, ProviderError> {
        (**self).page_in(at, alloc)
    }
    fn count(&self) -> u64 {
        (**self).count()
    }
    fn fresh_page(&self, at: u64) -> Result<Value, ProviderError> {
        (**self).fresh_page(at)
    }
    fn fresh_page_in(
        &self,
        at: u64,
        alloc: ::guatiao::Alloc,
    ) -> Result<Value, ProviderError> {
        (**self).fresh_page_in(at, alloc)
    }
}
impl PagesOffers for ::guatiao::library::Instance<dyn Pages> {
    fn has_slot(&self, slot: PagesSlot) -> bool {
        (**self).has_slot(slot)
    }
}
impl ::core::convert::From<::guatiao::library::Instance<dyn Pages>>
for ::guatiao::__private::alloc::boxed::Box<dyn Pages> {
    fn from(instance: ::guatiao::library::Instance<dyn Pages>) -> Self {
        ::guatiao::__private::alloc::boxed::Box::new(instance)
    }
}
/// `Pages` for an implementation passing calls on to another, `inner`:
/// implement this in place of `Pages` and `PagesOffers`, writing only the
/// slots it changes.
///
/// A slot of a generation after `KNOWS` is not passed on: its method runs the
/// kind's default body over this wrapper, and `has_slot` says no, so a slot the
/// kind gains later does not slip past a wrapper written before it. A slot
/// answering a tree is called through a table as `<slot>_in`, which here calls
/// this wrapper's `<slot>` and copies the answer.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not say which slots of `Pages` it offers",
    label = "does not say which slots of `Pages` it offers",
    note = "one that answers by itself writes `impl PagesOffers for {Self} {{}}`; one that passes calls on to another `Pages` implements `PagesWrapper` in place of `Pages`"
)]
pub trait PagesWrapper: Send + Sync {
    /// The kind's newest generation this wrapper was written against:
    /// a slot of a later one is not passed on. The number for a
    /// wrapper that checks, changes or measures what a call carries;
    /// `u32::MAX`, every slot to come, for one that passes each call
    /// on as it came.
    const KNOWS: u32;
    /// The slots this wrapper answers by itself, which `has_slot`
    /// offers whatever `inner` offers.
    const OWN: &'static [PagesSlot] = &[];
    /// The implementation calls are passed on to.
    fn inner(&self) -> &dyn Pages;
    /// `page`, passed on to `inner`.
    fn page(&self, at: u64) -> Result<Value, ProviderError> {
        self.inner().page(at)
    }
    /// `count`, passed on to `inner`.
    fn count(&self) -> u64 {
        self.inner().count()
    }
    /// `fresh_page`, of generation 1: passed on to `inner` when `KNOWS` is 1 or
    /// more; else the kind's default body, run over this wrapper.
    fn fresh_page(&self, mut at: u64) -> Result<Value, ProviderError> {
        if 1 <= Self::KNOWS {
            self.inner().fresh_page(at)
        } else {
            at += 0;
            self.page(at)
        }
    }
    /// `page`, its answer built through `alloc`.
    ///
    /// What a call through a table runs: this wrapper's own `page`, never
    /// `inner`'s `page_in`, so a wrapper changing `page` is
    /// not bypassed. The answer is then copied into `alloc`; write this
    /// method too to build it there.
    #[allow(unused_variables)]
    fn page_in(&self, at: u64, alloc: ::guatiao::Alloc) -> Result<Value, ProviderError> {
        self.page(at)
    }
    /// `fresh_page`, its answer built through `alloc`.
    ///
    /// What a call through a table runs: this wrapper's own `fresh_page`, never
    /// `inner`'s `fresh_page_in`, so a wrapper changing `fresh_page` is
    /// not bypassed. The answer is then copied into `alloc`; write this
    /// method too to build it there.
    #[allow(unused_variables)]
    fn fresh_page_in(
        &self,
        at: u64,
        alloc: ::guatiao::Alloc,
    ) -> Result<Value, ProviderError> {
        self.fresh_page(at)
    }
    /// Whether this wrapper offers `slot`: one `OWN` names, or one of a
    /// generation up to `KNOWS` that `inner` offers.
    fn has_slot(&self, slot: PagesSlot) -> bool {
        Self::OWN.contains(&slot)
            || (slot.since() <= Self::KNOWS && PagesOffers::has_slot(self.inner(), slot))
    }
}
impl<__W: PagesWrapper> PagesOffers for __W {
    fn has_slot(&self, slot: PagesSlot) -> bool {
        <__W as PagesWrapper>::has_slot(self, slot)
    }
}
impl<__W: PagesWrapper> Pages for __W {
    fn page(&self, at: u64) -> Result<Value, ProviderError> {
        <__W as PagesWrapper>::page(self, at)
    }
    fn page_in(&self, at: u64, alloc: ::guatiao::Alloc) -> Result<Value, ProviderError> {
        <__W as PagesWrapper>::page_in(self, at, alloc)
    }
    fn count(&self) -> u64 {
        <__W as PagesWrapper>::count(self)
    }
    fn fresh_page(&self, at: u64) -> Result<Value, ProviderError> {
        <__W as PagesWrapper>::fresh_page(self, at)
    }
    fn fresh_page_in(
        &self,
        at: u64,
        alloc: ::guatiao::Alloc,
    ) -> Result<Value, ProviderError> {
        <__W as PagesWrapper>::fresh_page_in(self, at, alloc)
    }
}
