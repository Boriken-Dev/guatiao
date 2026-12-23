// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A slot lending `&mut [R]` of a record: the slice is the caller's for the
//! whole call, a slot written drops what it held on the side that writes,
//! every slot stays a valid record after an error or a panic, the slice is
//! checked on entry without reading a record, and the layout is part of
//! the table's hash.

#![cfg(feature = "provider")]

use core::ffi::c_void;
use core::sync::atomic::{AtomicUsize, Ordering};

use guatiao::library::kind::fnv1a;
use guatiao::library::{Kind, KindMismatch, Object, ProviderError};
use guatiao::{RecordLayout, Status};

/// A piece of memory and how to give it back.
#[derive(guatiao::RecordLayout)]
#[repr(C)]
pub struct Chunk {
    data: *mut u8,
    len: usize,
    release: Option<unsafe extern "C" fn(data: *mut u8, len: usize)>,
}

/// A chunk that owns its memory and releases it once, when dropped.
#[derive(guatiao::RecordLayout)]
#[repr(transparent)]
pub struct Owned(Chunk);

// SAFETY: an `Owned` safe code makes is empty or made by `Owned::new`,
// whose memory stays until `release` runs, on any thread.
unsafe impl Send for Owned {}
// SAFETY: as above; the layout is the derive's.
unsafe impl guatiao::Record for Owned {}

static RELEASED: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn release(data: *mut u8, len: usize) {
    // SAFETY: `data` and `len` are a boxed slice `Owned::new` leaked.
    drop(unsafe { Box::from_raw(core::ptr::slice_from_raw_parts_mut(data, len)) });
    RELEASED.fetch_add(1, Ordering::SeqCst);
}

impl Owned {
    fn new(bytes: &[u8]) -> Owned {
        let boxed: Box<[u8]> = bytes.into();
        let len = boxed.len();
        Owned(Chunk {
            data: Box::into_raw(boxed).cast(),
            len,
            release: Some(release),
        })
    }

    fn bytes(&self) -> &[u8] {
        if self.0.data.is_null() {
            return &[];
        }
        // SAFETY: made by `new`, alive until dropped.
        unsafe { core::slice::from_raw_parts(self.0.data, self.0.len) }
    }
}

impl Default for Owned {
    fn default() -> Owned {
        Owned(Chunk {
            data: core::ptr::null_mut(),
            len: 0,
            release: None,
        })
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        if let Some(release) = self.0.release.take() {
            // SAFETY: what `new` leaked, released once.
            unsafe { release(self.0.data, self.0.len) };
        }
    }
}

#[guatiao::kind(object, name = "feed", records(Owned = 0xe870_c5f3))]
pub trait Feed: Send {
    /// Fills slots, from the first, and answers how many.
    fn fill(&mut self, slots: &mut [Owned]) -> Result<u64, ProviderError>;
}

/// Fills `fills` slots, then fails or panics as told.
struct Filler {
    fills: usize,
    then: Then,
}

#[derive(Clone, Copy)]
enum Then {
    Answer,
    Fail,
    Panic,
}

impl Feed for Filler {
    fn fill(&mut self, slots: &mut [Owned]) -> Result<u64, ProviderError> {
        for (i, slot) in slots.iter_mut().take(self.fills).enumerate() {
            *slot = Owned::new(format!("unit {i}").as_bytes());
        }
        match self.then {
            Then::Answer => Ok(self.fills.min(slots.len()) as u64),
            Then::Fail => Err(ProviderError::new(Status::GUATIAO_ERR_BUSY, "full")),
            Then::Panic => panic!("the filler stops"),
        }
    }
}

fn feed(fills: usize, then: Then) -> Object<dyn Feed> {
    Filler { fills, then }.into_object()
}

/// Serialises the tests that read [`RELEASED`].
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn counted<R>(f: impl FnOnce() -> R) -> (R, usize) {
    let before = RELEASED.load(Ordering::SeqCst);
    let r = f();
    (r, RELEASED.load(Ordering::SeqCst) - before)
}

#[test]
fn the_layout_is_part_of_the_floor_hash_and_the_description() {
    assert_eq!(<Owned as RecordLayout>::LAYOUT, 0xe870_c5f3);
    assert_eq!(
        <dyn Feed as Kind>::FLOOR_HASH,
        fnv1a("object;fill(&mut[Owned#e870c5f3])->Result<u64,ProviderError>")
    );
    let described = FeedVtable::description();
    assert!(
        described.contains(r#""type":"records","record":"Owned","layout":3899704819"#),
        "{described}"
    );
}

#[test]
fn a_written_slot_drops_what_it_held_once_on_the_side_that_writes() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut feed = feed(2, Then::Answer);
    let mut slots: Vec<Owned> = vec![
        Owned::new(b"old 0"),
        Owned::new(b"old 1"),
        Owned::new(b"kept"),
    ];
    let (answer, released) = counted(|| feed.fill(&mut slots));
    assert_eq!(answer.expect("filled"), 2);
    assert_eq!(released, 2, "the callee dropped the two it overwrote");
    assert_eq!(slots[0].bytes(), b"unit 0");
    assert_eq!(slots[1].bytes(), b"unit 1");
    assert_eq!(slots[2].bytes(), b"kept");
    let ((), released) = counted(|| drop(slots));
    assert_eq!(released, 3, "each record the caller holds, once");
}

#[test]
fn after_an_error_or_a_panic_every_slot_is_a_record_and_the_callers() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    for then in [Then::Fail, Then::Panic] {
        let mut feed = feed(1, then);
        let mut slots: Vec<Owned> = (0..3).map(|_| Owned::default()).collect();
        let why = feed.fill(&mut slots).expect_err("it stops");
        let expected = match then {
            Then::Fail => Status::GUATIAO_ERR_BUSY,
            _ => Status::GUATIAO_ERR_INTERNAL,
        };
        assert_eq!(why.status, expected);
        assert_eq!(
            slots[0].bytes(),
            b"unit 0",
            "filled before it stopped, and kept"
        );
        assert!(slots[1].bytes().is_empty() && slots[2].bytes().is_empty());
        let ((), released) = counted(|| drop(slots));
        assert_eq!(released, 1, "the one filled is the caller's to release");
    }
}

#[test]
fn records_outlive_the_object_and_are_released_on_another_thread() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let mut feed = feed(4, Then::Answer);
    let mut slots: Vec<Owned> = (0..4).map(|_| Owned::default()).collect();
    feed.fill(&mut slots).expect("filled");
    drop(feed);
    let (released, during) = counted(|| {
        std::thread::spawn(move || {
            assert_eq!(slots[3].bytes(), b"unit 3");
            drop(slots);
        })
        .join()
        .expect("the thread released them")
    });
    let () = released;
    assert_eq!(during, 4);
}

/// The table of `feed`, and its `ctx`, as a C caller holds them.
fn raw_slot(feed: &Object<dyn Feed>) -> (&FeedVtable, *mut c_void) {
    // SAFETY: an object of this kind carries this kind's table.
    (unsafe { &*feed.table().cast::<FeedVtable>() }, feed.ctx())
}

type Records = __guatiao_records_Feed::guatiao_records_Owned<'static>;

fn records(ptr: *mut Owned, len: usize) -> Records {
    Records {
        ptr,
        len,
        _borrows: core::marker::PhantomData,
    }
}

#[test]
fn a_misaligned_null_or_over_long_slice_is_refused_before_the_method_runs() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let object = feed(1, Then::Answer);
    let (table, ctx) = raw_slot(&object);
    let fill = table.fill.expect("a full table");
    let mut slots = [Owned::default(), Owned::default()];
    let aligned = slots.as_mut_ptr();
    let misaligned = aligned.cast::<u8>().wrapping_add(1).cast::<Owned>();
    let over_long = isize::MAX as usize / size_of::<Owned>() + 1;
    for (ptr, len, what) in [
        (misaligned, 1, "aligned"),
        (core::ptr::null_mut(), 3, "null"),
        (aligned, over_long, "longer"),
    ] {
        let mut out = 0u64;
        let mut err = ProviderError::none();
        // SAFETY: the object's own table and ctx, writable out and error
        // slots, and records the shim must refuse without reading.
        let status = unsafe { fill(ctx, records(ptr, len), &mut out, &mut err) };
        assert_eq!(status, Status::GUATIAO_ERR_BAD_VALUE, "{what}");
        let message = err.message().to_string();
        assert!(message.contains(what), "{what}: {message}");
        assert!(slots[0].bytes().is_empty(), "the method never ran");
    }
    let mut out = 7u64;
    let mut err = ProviderError::none();
    // SAFETY: as above; null with length 0 is an empty slice.
    let status = unsafe { fill(ctx, records(core::ptr::null_mut(), 0), &mut out, &mut err) };
    assert_eq!(status, Status::GUATIAO_OK);
    assert_eq!(out, 0, "an empty slice, filled with nothing");
    drop(object);
    drop(slots);
}

mod other_layout {
    use guatiao::library::ProviderError;

    /// `Chunk` with a capacity: another layout under the same name.
    #[derive(guatiao::RecordLayout)]
    #[repr(C)]
    pub struct Owned {
        data: *mut u8,
        len: usize,
        cap: usize,
        release: Option<unsafe extern "C" fn(data: *mut u8, len: usize)>,
    }
    // SAFETY: never made in this test; the layout is the derive's.
    unsafe impl Send for Owned {}
    // SAFETY: as above.
    unsafe impl guatiao::Record for Owned {}

    #[guatiao::kind(object, name = "feed", records(Owned = 0xc6d6_0da7))]
    pub trait Feed: Send {
        /// Fills slots, from the first, and answers how many.
        fn fill(&mut self, slots: &mut [Owned]) -> Result<u64, ProviderError>;
    }
}

#[test]
fn a_table_built_for_another_layout_is_refused_when_it_is_bound() {
    assert_ne!(
        <dyn Feed as Kind>::FLOOR_HASH,
        <dyn other_layout::Feed as Kind>::FLOOR_HASH
    );
    let raw = feed(0, Then::Answer).into_raw();
    // SAFETY: `raw` came from `into_raw` and is handed over once; the
    // table it carries is checked against the other layout's hash.
    let Err(refused) = (unsafe { Object::<dyn other_layout::Feed>::from_raw(raw) }) else {
        panic!("another layout's table is refused");
    };
    assert!(
        matches!(refused, KindMismatch::HashMismatch { .. }),
        "{refused:?}"
    );
}
