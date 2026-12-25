// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A kind that grew, read by hand-written readers built at each of its
//! generations: every table a provider built at another generation is read
//! as the rules say, and every table that breaks one is refused, named.

use super::*;
use core::mem::offset_of;

const H0: u32 = 0x0a0a_0a0a;
const H1: u32 = 0x1111_1111;
const H2: u32 = 0x2222_2222;
const H3: u32 = 0x3333_3333;

type Answer = unsafe extern "C" fn(*mut c_void, *mut i64) -> Status;

/// The kind as each reader sees it: `page` it was born with, `fresh` of
/// generation 1, `forget` of generation 2.
trait Pages: Send + Sync {
    fn page(&self) -> i64;
    fn fresh(&self) -> i64 {
        -1
    }
    fn forget(&self) -> i64 {
        -2
    }
}

#[repr(C)]
struct Born {
    header: KindHeader,
    page: Option<Answer>,
}

#[repr(C)]
struct Grown1 {
    header: KindHeader,
    page: Option<Answer>,
    pages_generation_1: usize,
    fresh: Option<Answer>,
}

#[repr(C)]
struct Grown2 {
    header: KindHeader,
    page: Option<Answer>,
    pages_generation_1: usize,
    fresh: Option<Answer>,
    pages_generation_2: usize,
    forget: Option<Answer>,
}

/// A reader built when the kind was born, and one at each later generation.
trait At0: Pages {}
trait At1: Pages {}
trait At2: Pages {}

macro_rules! reader {
    ($dyn:ident, $table:ident, $floor:expr, $generations:expr, $fresh:expr, $forget:expr) => {
        impl Kind for dyn $dyn {
            const NAME: &'static str = "pages";
            type Vtable = $table;
            const FLOOR: usize = $floor;
            const FLOOR_HASH: u32 = H0;
            const GENERATIONS: &'static [(usize, u32)] = $generations;
            const REQUIRED: &'static [(&'static str, usize)] =
                &[("page", offset_of!($table, page) + size_of::<usize>())];

            fn as_dyn(remote: &Remote<Self>) -> &Self {
                remote
            }
            fn as_dyn_mut(remote: &mut Remote<Self>) -> &mut Self {
                remote
            }
            fn boxed(remote: Remote<Self>) -> Box<Self> {
                Box::new(remote)
            }
            fn shared(remote: Remote<Self>) -> Arc<Self> {
                Arc::new(remote)
            }
        }

        impl Pages for Remote<dyn $dyn> {
            fn page(&self) -> i64 {
                call(self, offset_of!($table, page)).expect("a required slot")
            }
            fn fresh(&self) -> i64 {
                let offset: Option<usize> = $fresh;
                offset.and_then(|o| call(self, o)).unwrap_or(-1)
            }
            fn forget(&self) -> i64 {
                let offset: Option<usize> = $forget;
                offset.and_then(|o| call(self, o)).unwrap_or(-2)
            }
        }

        impl $dyn for Remote<dyn $dyn> {}
    };
}

reader!(At0, Born, size_of::<Born>(), &[], None, None);
reader!(
    At1,
    Grown1,
    offset_of!(Grown1, pages_generation_1),
    &[(offset_of!(Grown1, pages_generation_1), H1)],
    Some(offset_of!(Grown1, fresh)),
    None
);
reader!(
    At2,
    Grown2,
    offset_of!(Grown2, pages_generation_1),
    &[
        (offset_of!(Grown2, pages_generation_1), H1),
        (offset_of!(Grown2, pages_generation_2), H2)
    ],
    Some(offset_of!(Grown2, fresh)),
    Some(offset_of!(Grown2, forget))
);

/// Calls the slot at `offset`, `None` when the table does not offer it.
fn call<K: ?Sized + Kind>(remote: &Remote<K>, offset: usize) -> Option<i64> {
    // SAFETY: every slot of these tables is an `Answer`.
    let f: Answer = unsafe { remote.slot(offset) }?;
    let mut out = 0;
    // SAFETY: the slot's own signature, with a writable out.
    assert_eq!(unsafe { f(remote.ctx(), &mut out) }, Status::GUATIAO_OK);
    Some(out)
}

unsafe extern "C" fn page(_: *mut c_void, out: *mut i64) -> Status {
    // SAFETY: the caller's out.
    unsafe { out.write(10) };
    Status::GUATIAO_OK
}

unsafe extern "C" fn fresh(_: *mut c_void, out: *mut i64) -> Status {
    // SAFETY: as above.
    unsafe { out.write(11) };
    Status::GUATIAO_OK
}

unsafe extern "C" fn forget(_: *mut c_void, out: *mut i64) -> Status {
    // SAFETY: as above.
    unsafe { out.write(12) };
    Status::GUATIAO_OK
}

/// One word of a table being written.
#[derive(Clone, Copy)]
enum W {
    Slot(Answer),
    Null,
    Hash(u32),
    Raw(usize),
}

/// A table of `words` after a header naming `hash` and `size` bytes (the
/// table's own size when `None`): words as pointers, so a slot keeps its
/// function's provenance.
fn table(hash: u32, size: Option<usize>, words: &[W]) -> Vec<*const c_void> {
    let header_words = size_of::<KindHeader>().div_ceil(size_of::<usize>());
    let mut out = vec![core::ptr::null::<c_void>(); header_words];
    for w in words {
        out.push(match *w {
            W::Slot(f) => (f as *const ()).cast::<c_void>(),
            W::Null => core::ptr::null(),
            W::Hash(h) => core::ptr::without_provenance(h as usize),
            W::Raw(r) => core::ptr::without_provenance(r),
        });
    }
    let size = size.unwrap_or(out.len() * size_of::<usize>());
    // SAFETY: the vector holds at least a header's bytes, aligned for it.
    unsafe {
        out.as_mut_ptr()
            .cast::<KindHeader>()
            .write(KindHeader::new(size, hash));
    }
    out
}

fn bytes(words: &[*const c_void]) -> usize {
    words.len() * size_of::<usize>()
}

fn read<K: ?Sized + Kind>(t: &[*const c_void]) -> Result<Remote<K>, KindMismatch> {
    // SAFETY: a table this test built, read for the kind it was built
    // for, every slot an `Answer`, alive for the test.
    unsafe { Remote::<K>::from_raw(t.as_ptr().cast(), bytes(t), core::ptr::null_mut()) }
}

fn born() -> Vec<*const c_void> {
    table(H0, None, &[W::Slot(page)])
}

fn grown1() -> Vec<*const c_void> {
    table(H0, None, &[W::Slot(page), W::Hash(H1), W::Slot(fresh)])
}

fn grown2() -> Vec<*const c_void> {
    table(
        H0,
        None,
        &[
            W::Slot(page),
            W::Hash(H1),
            W::Slot(fresh),
            W::Hash(H2),
            W::Slot(forget),
        ],
    )
}

/// A table of a generation no reader here knows: 3, with a slot.
fn grown3() -> Vec<*const c_void> {
    table(
        H0,
        None,
        &[
            W::Slot(page),
            W::Hash(H1),
            W::Slot(fresh),
            W::Hash(H2),
            W::Slot(forget),
            W::Hash(H3),
            W::Slot(page),
        ],
    )
}

/// What a reader answers over a table: generations, then each slot.
fn answers<K: ?Sized + Kind>(t: &[*const c_void]) -> (usize, i64, i64, i64)
where
    Remote<K>: Pages,
{
    let remote = read::<K>(t).expect("taken");
    (
        remote.generations(),
        remote.page(),
        remote.fresh(),
        remote.forget(),
    )
}

#[test]
fn a_table_of_the_readers_generation_is_read_whole() {
    assert_eq!(answers::<dyn At0>(&born()), (1, 10, -1, -2));
    assert_eq!(answers::<dyn At1>(&grown1()), (2, 10, 11, -2));
    assert_eq!(answers::<dyn At2>(&grown2()), (3, 10, 11, 12));
}

#[test]
fn an_older_table_is_taken_and_its_later_slots_are_absent() {
    assert_eq!(answers::<dyn At2>(&born()), (1, 10, -1, -2));
    assert_eq!(answers::<dyn At2>(&grown1()), (2, 10, 11, -2));
    assert_eq!(answers::<dyn At1>(&born()), (1, 10, -1, -2));
    let table = grown1();
    let remote = read::<dyn At2>(&table).unwrap();
    assert!(remote.offers(offset_of!(Grown2, fresh)));
    assert!(!remote.offers(offset_of!(Grown2, forget)), "past the table");
}

#[test]
fn a_newer_table_is_taken_and_what_lies_past_the_reader_is_not_read() {
    assert_eq!(answers::<dyn At0>(&grown2()), (1, 10, -1, -2));
    assert_eq!(answers::<dyn At1>(&grown3()), (2, 10, 11, -2));
    assert_eq!(answers::<dyn At2>(&grown3()), (3, 10, 11, 12));
    // A word past the reader's generations holding anything at all, and a
    // size ending nowhere the reader knows: neither is looked at.
    let odd = table(
        H0,
        None,
        &[
            W::Slot(page),
            W::Hash(H1),
            W::Slot(fresh),
            W::Raw(usize::MAX),
            W::Null,
            W::Null,
        ],
    );
    assert_eq!(answers::<dyn At1>(&odd), (2, 10, 11, -2));
    assert_eq!(answers::<dyn At0>(&odd), (1, 10, -1, -2));
}

#[test]
fn a_hash_word_that_is_another_is_refused_naming_kind_and_generation() {
    let other = table(H0, None, &[W::Slot(page), W::Hash(H1 + 1), W::Slot(fresh)]);
    let refused = read::<dyn At2>(&other).expect_err("another generation 1");
    assert_eq!(
        refused,
        KindMismatch::GenerationHash {
            kind: "pages".into(),
            generation: 1,
            expected: H1,
            found: H1 as usize + 1,
        }
    );
    let said = refused.to_string();
    assert!(
        said.contains("generation 1 of `pages` was built from another declaration"),
        "{said}"
    );
    let second = table(
        H0,
        None,
        &[
            W::Slot(page),
            W::Hash(H1),
            W::Slot(fresh),
            W::Hash(H1),
            W::Slot(forget),
        ],
    );
    assert!(matches!(
        read::<dyn At2>(&second),
        Err(KindMismatch::GenerationHash { generation: 2, .. })
    ));
    // The reader of generation 1 never reads generation 2's word.
    assert_eq!(answers::<dyn At1>(&second), (2, 10, 11, -2));
    // Generation 0's hash is the header's, refused as it always was.
    let floor = table(H0 + 1, None, &[W::Slot(page)]);
    assert!(matches!(
        read::<dyn At2>(&floor),
        Err(KindMismatch::HashMismatch { .. })
    ));
}

#[test]
fn a_word_of_zero_with_its_slots_null_is_a_generation_not_offered() {
    // What a table written for generation 0 is, built against a header of
    // generation 2: its unnamed fields are zero.
    let rebuilt = table(
        H0,
        None,
        &[W::Slot(page), W::Hash(0), W::Null, W::Hash(0), W::Null],
    );
    assert_eq!(answers::<dyn At2>(&rebuilt), (1, 10, -1, -2));
    // Generation 2 offered over a generation 1 that is not: everything up
    // to generation 2 is declared, and `fresh` is absent.
    let skipped = table(
        H0,
        None,
        &[
            W::Slot(page),
            W::Hash(0),
            W::Null,
            W::Hash(H2),
            W::Slot(forget),
        ],
    );
    assert_eq!(answers::<dyn At2>(&skipped), (3, 10, -1, 12));
    // A generation offered with a slot left null: declared, the slot absent.
    let partial = table(H0, None, &[W::Slot(page), W::Hash(H1), W::Null]);
    assert_eq!(answers::<dyn At1>(&partial), (2, 10, -1, -2));
}

#[test]
fn a_word_of_zero_beside_a_filled_slot_is_refused_naming_the_generation() {
    let forgot = table(H0, None, &[W::Slot(page), W::Hash(0), W::Slot(fresh)]);
    let refused = read::<dyn At1>(&forgot).expect_err("a slot filled, no hash");
    assert_eq!(
        refused,
        KindMismatch::GenerationUnstated {
            kind: "pages".into(),
            generation: 1,
        }
    );
    assert!(
        refused
            .to_string()
            .contains("generation 1 of `pages` fills a slot and its hash word is 0"),
        "{refused}"
    );
    // The reader built when the kind was born never looks.
    assert_eq!(answers::<dyn At0>(&forgot), (1, 10, -1, -2));
}

#[test]
fn a_table_ending_inside_a_generation_is_refused_naming_the_sizes() {
    let word = size_of::<usize>();
    let floor = 8 + word;
    // The hash word of generation 1 and nothing after it.
    let cut = table(
        H0,
        Some(floor + word),
        &[W::Slot(page), W::Hash(H1), W::Slot(fresh)],
    );
    let refused = read::<dyn At2>(&cut).expect_err("inside generation 1");
    assert_eq!(
        refused,
        KindMismatch::GenerationSize {
            size: floor + word,
            ends: vec![floor, floor + 2 * word, floor + 4 * word],
        }
    );
    let said = refused.to_string();
    let want = format!(
        "the table is {} bytes, which is where no generation of the kind ends: {floor}, {} or {} \
         bytes, or more than {}",
        floor + word,
        floor + 2 * word,
        floor + 4 * word,
        floor + 4 * word
    );
    assert_eq!(said, want);
    // Below generation 0 is below the floor, as it always was.
    let short = table(H0, Some(8), &[W::Slot(page)]);
    assert!(matches!(
        read::<dyn At2>(&short),
        Err(KindMismatch::BelowFloor { size: 8, .. })
    ));
}

#[test]
fn a_table_naming_no_hash_is_unchecked_in_its_generations_too() {
    // `from_raw` alone takes a header naming no hash; its generation words
    // may be 0 beside filled slots.
    let unchecked = table(0, None, &[W::Slot(page), W::Hash(0), W::Slot(fresh)]);
    assert_eq!(answers::<dyn At1>(&unchecked), (2, 10, 11, -2));
    let wrong = table(0, None, &[W::Slot(page), W::Hash(7), W::Slot(fresh)]);
    assert!(matches!(
        read::<dyn At1>(&wrong),
        Err(KindMismatch::GenerationHash { generation: 1, .. })
    ));
}

#[test]
fn a_lent_table_is_read_by_the_same_rules() {
    let older = born();
    let raw = ObjectRaw {
        table: older.as_ptr().cast(),
        size: bytes(&older),
        ctx: core::ptr::null_mut(),
    };
    // SAFETY: a table of the kind, every slot an `Answer`, alive for the
    // test, called from this thread alone.
    let lent = unsafe { Borrowed::<dyn At2>::from_raw(&raw) }.expect("an older table lent");
    assert_eq!((lent.generations(), lent.fresh()), (1, -1));
    let other = table(H0, None, &[W::Slot(page), W::Hash(H3), W::Slot(fresh)]);
    let raw = ObjectRaw {
        table: other.as_ptr().cast(),
        size: bytes(&other),
        ctx: core::ptr::null_mut(),
    };
    // SAFETY: as above.
    let refused = unsafe { BorrowedMut::<dyn At2>::from_raw(&raw) }.expect_err("another hash");
    assert!(matches!(
        refused,
        KindMismatch::GenerationHash { generation: 1, .. }
    ));
}

/// A provider whose one table is `t`, with `not_code` as the loader found
/// it: the words it let through for being no code that fits in 32 bits.
fn view_of(t: &[*const c_void], not_code: Vec<usize>) -> crate::library::raw::ProviderView {
    crate::library::raw::ProviderView {
        kinds: vec!["pages".to_string()],
        id: "p".to_string(),
        display_name: String::new(),
        config: None,
        vtable: core::ptr::null(),
        vtable_size: 0,
        ctx: core::ptr::null_mut(),
        meta: None,
        version: None,
        available: None,
        create: None,
        destroy: None,
        kind_descriptions: None,
        hold: crate::library::raw::Hold::None,
        tables: vec![("pages".to_string(), t.as_ptr().cast(), bytes(t))],
        not_code: vec![("pages".to_string(), not_code)],
    }
}

#[test]
fn a_word_that_is_not_code_is_taken_where_a_generation_starts_and_nowhere_else() {
    let t = grown2();
    let words = vec![
        offset_of!(Grown2, pages_generation_1),
        offset_of!(Grown2, pages_generation_2),
    ];
    let remote = Remote::<dyn At2>::from_view(&view_of(&t, words.clone())).expect("hash words");
    assert_eq!(remote.generations(), 3);
    // An older reader never reads them.
    assert!(Remote::<dyn At0>::from_view(&view_of(&t, words)).is_ok());
    // One where a slot is: refused, named, whatever its value.
    let at = offset_of!(Grown2, fresh);
    let refused = Remote::<dyn At2>::from_view(&view_of(&t, vec![at])).expect_err("a slot");
    assert_eq!(
        refused,
        KindMismatch::NotCode {
            kind: "pages".into(),
            at,
        }
    );
    assert!(
        refused.to_string().contains(&format!(
            "holds a word at byte {at} that is not the library's code"
        )),
        "{refused}"
    );
    // The same word is past what a reader of generation 0 reads.
    assert!(Remote::<dyn At0>::from_view(&view_of(&t, vec![at])).is_ok());
}
