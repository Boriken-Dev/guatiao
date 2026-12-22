// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The gate's rules, with plain threads: home is a thread running a queue
//! of jobs and of the calls the gate posts it; every target is a real
//! C-ABI function, called through the function the gate wrapped.

#![cfg(feature = "gate")]
#![allow(clippy::std_instead_of_core, clippy::std_instead_of_alloc)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Barrier, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use guatiao::Str;
use guatiao_libffi::gate::{
    Gate, GateCall, guatiao_gate_close, guatiao_gate_enter, guatiao_gate_leave, guatiao_gate_new,
    guatiao_gate_run, guatiao_gate_wrap,
};

const BUSY: u32 = 14;

/// The grace every gate here is made with, in milliseconds.
const GRACE_MS: u32 = 50;

// ---- home --------------------------------------------------------------

/// Who is running: an address only this thread has.
unsafe extern "C" fn current() -> *mut c_void {
    thread_local!(static ME: u8 = const { 0 });
    ME.with(|me| me as *const u8 as *mut c_void)
}

fn me() -> usize {
    // SAFETY: plain thread-local read.
    unsafe { current() as usize }
}

enum Job {
    Run(usize),
    Do(Box<dyn FnOnce() + Send>),
}

const HOMES: usize = 32;
static QUEUES: [Mutex<Option<Sender<Job>>>; HOMES] = [const { Mutex::new(None) }; HOMES];
static POSTED: [AtomicUsize; HOMES] = [const { AtomicUsize::new(0) }; HOMES];
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn post_to(slot: usize, call: *mut GateCall) {
    POSTED[slot].fetch_add(1, SeqCst);
    let queue = QUEUES[slot].lock().unwrap();
    queue
        .as_ref()
        .unwrap()
        .send(Job::Run(call as usize))
        .unwrap();
}

macro_rules! posts {
    ($($n:literal)*) => {
        const POSTS: [unsafe extern "C" fn(*mut GateCall); HOMES] = [$({
            unsafe extern "C" fn post(call: *mut GateCall) {
                post_to($n, call)
            }
            post
        }),*];
    };
}
posts!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31);

/// A thread with a queue: it made the gate, so it is the gate's home.
struct Home {
    slot: usize,
    gate: usize,
    id: usize,
    tx: Sender<Job>,
    thread: Option<JoinHandle<()>>,
}

impl Home {
    fn new(timeout_ms: u32) -> Home {
        let slot = NEXT.fetch_add(1, SeqCst);
        assert!(slot < HOMES, "more homes than post functions");
        let (tx, rx) = channel::<Job>();
        *QUEUES[slot].lock().unwrap() = Some(tx.clone());
        let (made_tx, made_rx) = channel();
        let thread = thread::spawn(move || {
            // SAFETY: both functions are callable from any thread.
            let gate =
                unsafe { guatiao_gate_new(Some(current), Some(POSTS[slot]), timeout_ms, GRACE_MS) };
            made_tx.send((gate as usize, me())).unwrap();
            while let Ok(job) = rx.recv() {
                match job {
                    // SAFETY: posted by the gate, on home.
                    Job::Run(call) => unsafe { guatiao_gate_run(call as *mut GateCall) },
                    Job::Do(f) => f(),
                }
            }
        });
        let (gate, id) = made_rx.recv().unwrap();
        assert_ne!(gate, 0);
        Home {
            slot,
            gate,
            id,
            tx,
            thread: Some(thread),
        }
    }

    fn gate(&self) -> *mut Gate {
        self.gate as *mut Gate
    }

    fn posted(&self) -> usize {
        POSTED[self.slot].load(SeqCst)
    }

    /// Runs `f` on home and answers what it did.
    fn on<R: Send + 'static>(&self, f: impl FnOnce() -> R + Send + 'static) -> R {
        let (tx, rx) = channel();
        self.tx
            .send(Job::Do(Box::new(move || tx.send(f()).unwrap())))
            .unwrap();
        rx.recv().unwrap()
    }

    /// Queues `f` on home without waiting for it.
    fn queue(&self, f: impl FnOnce() + Send + 'static) {
        self.tx.send(Job::Do(Box::new(f))).unwrap();
    }

    /// Waits until home has run everything queued so far.
    fn settle(&self) {
        self.on(|| ());
    }

    fn wrap<F: Copy>(&self, target: *mut c_void, signature: &str) -> F {
        // SAFETY: a gate that lives for the process, a target of the
        // signature named.
        let f = unsafe { guatiao_gate_wrap(self.gate(), target, Str::new(signature)) };
        assert!(!f.is_null(), "{signature} was refused");
        assert_eq!(size_of::<F>(), size_of::<*mut c_void>());
        // SAFETY: the caller names the function type of `signature`.
        unsafe { core::mem::transmute_copy(&f) }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        QUEUES[self.slot].lock().unwrap().take();
        let (tx, _) = channel();
        self.tx = tx;
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
    }
}

/// Runs `f` on a thread of its own and answers what it did.
fn foreign<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    thread::spawn(f).join().unwrap()
}

// ---- targets: every letter, at its extremes ---------------------------

#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Ints {
    on: usize,
    ctx: usize,
    i8_: i8,
    i16_: i16,
    i32_: i32,
    i64_: i64,
    u8_: u8,
    u16_: u16,
    u32_: u32,
    u64_: u64,
    z: usize,
    n: isize,
    tail: i8,
}

type IntsFn = unsafe extern "C" fn(
    *mut c_void,
    i8,
    i16,
    i32,
    i64,
    u8,
    u16,
    u32,
    u64,
    usize,
    isize,
    i8,
    *mut Ints,
) -> u32;

/// Thirteen arguments: the last ones on the stack on every platform.
#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn ints(
    ctx: *mut c_void,
    a: i8,
    b: i16,
    c: i32,
    d: i64,
    e: u8,
    f: u16,
    g: u32,
    h: u64,
    z: usize,
    n: isize,
    tail: i8,
    out: *mut Ints,
) -> u32 {
    let seen = Ints {
        on: me(),
        ctx: ctx as usize,
        i8_: a,
        i16_: b,
        i32_: c,
        i64_: d,
        u8_: e,
        u16_: f,
        u32_: g,
        u64_: h,
        z,
        n,
        tail,
    };
    // SAFETY: the caller's out slot.
    unsafe { out.write(seen) };
    u32::MAX - 1
}

const INTS: &str = "u(p1248acegzn1p)";

fn call_ints(f: IntsFn, ctx: usize, low: bool) -> (u32, Ints) {
    let mut out = Ints::default();
    let status = if low {
        // SAFETY: a function of `INTS`.
        unsafe {
            f(
                ctx as *mut c_void,
                i8::MIN,
                i16::MIN,
                i32::MIN,
                i64::MIN,
                0,
                0,
                0,
                0,
                0,
                isize::MIN,
                i8::MIN,
                &mut out,
            )
        }
    } else {
        // SAFETY: as above.
        unsafe {
            f(
                ctx as *mut c_void,
                i8::MAX,
                i16::MAX,
                i32::MAX,
                i64::MAX,
                u8::MAX,
                u16::MAX,
                u32::MAX,
                u64::MAX,
                usize::MAX,
                isize::MAX,
                -1,
                &mut out,
            )
        }
    };
    (status, out)
}

fn expect_ints(seen: Ints, ctx: usize, low: bool, on: usize) {
    let want = if low {
        Ints {
            on,
            ctx,
            i8_: i8::MIN,
            i16_: i16::MIN,
            i32_: i32::MIN,
            i64_: i64::MIN,
            u8_: 0,
            u16_: 0,
            u32_: 0,
            u64_: 0,
            z: 0,
            n: isize::MIN,
            tail: i8::MIN,
        }
    } else {
        Ints {
            on,
            ctx,
            i8_: i8::MAX,
            i16_: i16::MAX,
            i32_: i32::MAX,
            i64_: i64::MAX,
            u8_: u8::MAX,
            u16_: u16::MAX,
            u32_: u32::MAX,
            u64_: u64::MAX,
            z: usize::MAX,
            n: isize::MAX,
            tail: -1,
        }
    };
    assert_eq!(seen, want);
}

type FloatsFn =
    unsafe extern "C" fn(f32, f64, f32, f64, f32, f64, f32, f64, f32, f64, *mut [u64; 11]) -> u32;

/// Ten floating-point arguments: more than any platform's registers.
#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn floats(
    a: f32,
    b: f64,
    c: f32,
    d: f64,
    e: f32,
    f: f64,
    g: f32,
    h: f64,
    i: f32,
    j: f64,
    out: *mut [u64; 11],
) -> u32 {
    let bits = [
        u64::from(a.to_bits()),
        b.to_bits(),
        u64::from(c.to_bits()),
        d.to_bits(),
        u64::from(e.to_bits()),
        f.to_bits(),
        u64::from(g.to_bits()),
        h.to_bits(),
        u64::from(i.to_bits()),
        j.to_bits(),
        me() as u64,
    ];
    // SAFETY: the caller's out slot.
    unsafe { out.write(bits) };
    7
}

const FLOATS: &str = "u(fdfdfdfdfdp)";

const F32S: [f32; 5] = [
    f32::MAX,
    f32::MIN_POSITIVE,
    -0.0,
    f32::NEG_INFINITY,
    f32::from_bits(0x7fc0_0001),
];
const F64S: [f64; 5] = [
    f64::MIN,
    5e-324,
    f64::INFINITY,
    -0.0,
    f64::from_bits(0x7ff8_0000_0000_0001),
];

fn call_floats(f: FloatsFn) -> (u32, [u64; 11]) {
    let mut out = [0u64; 11];
    // SAFETY: a function of `FLOATS`.
    let status = unsafe {
        f(
            F32S[0], F64S[0], F32S[1], F64S[1], F32S[2], F64S[2], F32S[3], F64S[3], F32S[4],
            F64S[4], &mut out,
        )
    };
    (status, out)
}

fn expect_floats(seen: [u64; 11], on: usize) {
    let want: Vec<u64> = (0..5)
        .flat_map(|i| [u64::from(F32S[i].to_bits()), F64S[i].to_bits()])
        .chain([on as u64])
        .collect();
    assert_eq!(seen.to_vec(), want);
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
struct View {
    ptr: *const u8,
    len: usize,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Object {
    table: *const c_void,
    size: usize,
    ctx: *mut c_void,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Hfa {
    a: f32,
    b: f32,
    c: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mixed {
    a: i8,
    b: f64,
    c: u16,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Small {
    a: u8,
    b: i8,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Nested {
    inner: Small,
    d: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Structs {
    on: usize,
    view: View,
    object: Object,
    hfa: Hfa,
    mixed: Mixed,
    nested: Nested,
}

// SAFETY: the pointers in it are numbers to compare, never followed.
unsafe impl Send for Structs {}

type StructsFn =
    unsafe extern "C" fn(*mut c_void, View, Object, Hfa, Mixed, Nested, *mut Structs) -> u32;

unsafe extern "C" fn structs(
    _ctx: *mut c_void,
    view: View,
    object: Object,
    hfa: Hfa,
    mixed: Mixed,
    nested: Nested,
    out: *mut Structs,
) -> u32 {
    // SAFETY: the caller's out slot.
    unsafe {
        out.write(Structs {
            on: me(),
            view,
            object,
            hfa,
            mixed,
            nested,
        })
    };
    0
}

const STRUCTS: &str = "u(p{pz}{pzp}{fff}{1dc}{{a1}d}p)";

fn the_structs() -> Structs {
    Structs {
        on: 0,
        view: View {
            ptr: usize::MAX as *const u8,
            len: usize::MAX,
        },
        object: Object {
            table: core::ptr::without_provenance(1),
            size: usize::MAX - 1,
            ctx: usize::MAX as *mut c_void,
        },
        hfa: Hfa {
            a: f32::MAX,
            b: f32::MIN_POSITIVE,
            c: -f32::MAX,
        },
        mixed: Mixed {
            a: i8::MIN,
            b: f64::MAX,
            c: u16::MAX,
        },
        nested: Nested {
            inner: Small {
                a: u8::MAX,
                b: i8::MIN,
            },
            d: f64::MIN_POSITIVE,
        },
    }
}

fn call_structs(f: StructsFn) -> (u32, Structs) {
    let s = the_structs();
    let mut out = s;
    // SAFETY: a function of `STRUCTS`.
    let status = unsafe {
        f(
            core::ptr::null_mut(),
            s.view,
            s.object,
            s.hfa,
            s.mixed,
            s.nested,
            &mut out,
        )
    };
    (status, out)
}

type BoolFn = unsafe extern "C" fn(*mut c_void, u8) -> bool;

/// Answers whether `flag` is all ones; counts itself on the counter `ctx`
/// names, when it names one.
unsafe extern "C" fn answers_bool(ctx: *mut c_void, flag: u8) -> bool {
    if !ctx.is_null() {
        // SAFETY: a counter kept alive for the test.
        unsafe { &*(ctx as *const Counter) }.add(1);
    }
    flag == u8::MAX
}

type DestroyFn = unsafe extern "C" fn(*mut c_void);

/// Each `v(p)` target adds its argument to the counter its `ctx` names.
unsafe extern "C" fn destroy(ctx: *mut c_void) {
    // SAFETY: every caller passes a counter kept alive for the test.
    let counter = unsafe { &*(ctx as *const Counter) };
    counter.add(1);
}

type DestroyInstanceFn = unsafe extern "C" fn(*mut c_void, *mut c_void);

unsafe extern "C" fn destroy_instance(ctx: *mut c_void, instance: *mut c_void) {
    // SAFETY: as `destroy`.
    let counter = unsafe { &*(ctx as *const Counter) };
    counter.add(instance as usize);
}

/// A slot that answers after `ctx` milliseconds, `ctx + 1`, on home.
type SlowFn = unsafe extern "C" fn(*mut c_void, *mut usize) -> u32;

unsafe extern "C" fn slow(ctx: *mut c_void, out: *mut usize) -> u32 {
    thread::sleep(Duration::from_millis(ctx as u64));
    // SAFETY: the caller's out slot.
    unsafe { out.write(ctx as usize + 1) };
    0
}

/// How many times a target ran, and on which thread last.
#[derive(Default)]
struct Counter {
    count: AtomicUsize,
    on: AtomicUsize,
}

impl Counter {
    fn add(&self, n: usize) {
        self.count.fetch_add(n, SeqCst);
        self.on.store(me(), SeqCst);
    }

    fn count(&self) -> usize {
        self.count.load(SeqCst)
    }

    /// A pointer for a target's `ctx`, kept for the process.
    fn leak() -> (&'static Counter, usize) {
        let c: &'static Counter = Box::leak(Box::default());
        (c, c as *const Counter as usize)
    }
}

/// An `ints` call made from a thread of the caller's: its slot's answer.
fn ints_from(f: IntsFn, ctx: usize) -> (u32, Ints) {
    call_ints(f, ctx, false)
}

// ---- the rules -----------------------------------------------------------

#[test]
fn every_letter_crosses_at_its_extremes_on_home_and_from_another_thread() {
    let home = Home::new(10_000);
    let ints_fn: IntsFn = home.wrap(ints as *mut c_void, INTS);
    let floats_fn: FloatsFn = home.wrap(floats as *mut c_void, FLOATS);
    let structs_fn: StructsFn = home.wrap(structs as *mut c_void, STRUCTS);
    let bool_fn: BoolFn = home.wrap(answers_bool as *mut c_void, "b(pa)");
    let home_id = home.id;

    for low in [false, true] {
        let (status, seen) = home.on(move || call_ints(ints_fn, 0xc0ffee, low));
        assert_eq!(status, u32::MAX - 1);
        expect_ints(seen, 0xc0ffee, low, home_id);
        let (status, seen) = foreign(move || call_ints(ints_fn, 0xbeef, low));
        assert_eq!(status, u32::MAX - 1);
        expect_ints(seen, 0xbeef, low, home_id);
    }

    for (status, seen) in [
        home.on(move || call_floats(floats_fn)),
        foreign(move || call_floats(floats_fn)),
    ] {
        assert_eq!(status, 7);
        expect_floats(seen, home_id);
    }

    for (status, seen) in [
        home.on(move || call_structs(structs_fn)),
        foreign(move || call_structs(structs_fn)),
    ] {
        assert_eq!(status, 0);
        assert_eq!(
            seen,
            Structs {
                on: home_id,
                ..the_structs()
            }
        );
    }

    let (counter, ctx) = Counter::leak();
    for flag in [u8::MAX, 0] {
        // SAFETY: a function of `b(pa)` over a counter.
        assert_eq!(
            home.on(move || unsafe { bool_fn(ctx as *mut c_void, flag) }),
            flag == u8::MAX
        );
        assert_eq!(counter.on.load(SeqCst), home_id);
        counter.on.store(0, SeqCst);
        // SAFETY: as above.
        assert_eq!(
            foreign(move || unsafe { bool_fn(ctx as *mut c_void, flag) }),
            flag == u8::MAX
        );
        assert_eq!(counter.on.load(SeqCst), home_id);
    }
    assert_eq!(counter.count(), 4);
}

#[test]
fn home_calls_the_target_directly() {
    let home = Home::new(10_000);
    let f: IntsFn = home.wrap(ints as *mut c_void, INTS);
    let (counter, ctx) = Counter::leak();
    let d: DestroyFn = home.wrap(destroy as *mut c_void, "v(p)");
    let before = home.posted();
    let (status, seen) = home.on(move || {
        // SAFETY: a function of `v(p)` over a counter.
        unsafe { d(ctx as *mut c_void) };
        ints_from(f, 1)
    });
    assert_eq!(status, u32::MAX - 1);
    expect_ints(seen, 1, false, home.id);
    assert_eq!(
        counter.count(),
        1,
        "a destroy on home runs before it returns"
    );
    assert_eq!(home.posted(), before, "nothing was posted");
}

#[test]
fn a_void_call_with_more_arguments_is_waited_for() {
    let home = Home::new(10_000);
    let (counter, ctx) = Counter::leak();
    let f: DestroyInstanceFn = home.wrap(destroy_instance as *mut c_void, "v(pp)");
    // SAFETY: a function of `v(pp)` over a counter.
    foreign(move || unsafe { f(ctx as *mut c_void, 5 as *mut c_void) });
    assert_eq!(counter.count(), 5, "it ran before the caller went on");
    assert_eq!(counter.on.load(SeqCst), home.id);
}

#[test]
fn home_staying_inside_foreign_code_refuses_an_answering_call() {
    let home = Home::new(10_000);
    let f: IntsFn = home.wrap(ints as *mut c_void, INTS);
    let b: BoolFn = home.wrap(answers_bool as *mut c_void, "b(pa)");
    let (destroyed, dctx) = Counter::leak();
    let d: DestroyFn = home.wrap(destroy as *mut c_void, "v(p)");
    let (waited, wctx) = Counter::leak();
    let dv: DestroyInstanceFn = home.wrap(destroy_instance as *mut c_void, "v(pp)");
    let gate = home.gate;
    // Home enters foreign code twice and leaves once: still inside. That
    // foreign code starts a thread and waits for it.
    let (status, ret_bool, took, after) = home.on(move || {
        // SAFETY: on home.
        unsafe {
            guatiao_gate_enter(gate as *mut Gate);
            guatiao_gate_enter(gate as *mut Gate);
            guatiao_gate_leave(gate as *mut Gate);
        }
        let answers = thread::spawn(move || {
            let start = Instant::now();
            let (status, _) = ints_from(f, 3);
            // SAFETY: a function of `b(pa)`.
            let answered = unsafe { b(core::ptr::null_mut(), u8::MAX) };
            // SAFETY: a function of `v(p)` over a counter.
            unsafe { d(dctx as *mut c_void) };
            (status, answered, start.elapsed())
        })
        .join()
        .unwrap();
        let destroyed_inside = destroyed.count();
        // SAFETY: on home.
        unsafe { guatiao_gate_leave(gate as *mut Gate) };
        (answers.0, answers.1, answers.2, destroyed_inside)
    });
    assert_eq!(status, BUSY);
    assert!(!ret_bool);
    assert!(
        took >= Duration::from_millis(2 * u64::from(GRACE_MS)) && took < Duration::from_secs(2),
        "each of the two after the grace, not the timeout: {took:?}"
    );
    assert_eq!(after, 0, "the destroy waits for home");
    home.settle();
    assert_eq!(
        destroyed.count(),
        1,
        "the destroy arrives once home is free"
    );
    assert_eq!(destroyed.on.load(SeqCst), home.id);

    // A void call with more arguments waits while home is inside, and runs
    // once home leaves within the timeout.
    let (inside_count, caller) = home.on(move || {
        // SAFETY: on home.
        unsafe { guatiao_gate_enter(gate as *mut Gate) };
        let start = Instant::now();
        let caller = thread::spawn(move || {
            // SAFETY: a function of `v(pp)` over a counter.
            unsafe { dv(wctx as *mut c_void, 2 as *mut c_void) };
            start.elapsed()
        });
        thread::sleep(Duration::from_millis(100));
        let inside = waited.count();
        // SAFETY: on home.
        unsafe { guatiao_gate_leave(gate as *mut Gate) };
        (inside, caller)
    });
    // Home is back at its queue, where the call waits.
    let took = caller.join().unwrap();
    assert_eq!(inside_count, 0);
    assert!(took >= Duration::from_millis(100));
    assert_eq!(waited.count(), 2);
}

#[test]
fn a_run_of_short_calls_out_refuses_no_one() {
    let home = Home::new(60_000);
    let f: IntsFn = home.wrap(ints as *mut c_void, INTS);
    let gate = home.gate;
    // One long job of home's, all of it short calls into foreign code: the
    // caller starts inside one, and waits through the rest.
    let (tx, inside) = channel();
    home.queue(move || {
        for turn in 0..100 {
            // SAFETY: on home.
            unsafe { guatiao_gate_enter(gate as *mut Gate) };
            if turn == 0 {
                tx.send(()).unwrap();
            }
            thread::sleep(Duration::from_millis(2));
            // SAFETY: on home.
            unsafe { guatiao_gate_leave(gate as *mut Gate) };
        }
    });
    inside.recv().unwrap();
    let start = Instant::now();
    let (status, _) = foreign(move || ints_from(f, 5));
    assert_eq!(
        status,
        u32::MAX - 1,
        "answered, after {:?}",
        start.elapsed()
    );
    assert!(start.elapsed() >= Duration::from_millis(150));
}

#[test]
fn a_waiting_caller_is_refused_when_home_goes_out_and_stays() {
    let home = Home::new(60_000);
    let f: IntsFn = home.wrap(ints as *mut c_void, INTS);
    let gate = home.gate;
    let release = Arc::new(Barrier::new(2));
    let held = Arc::clone(&release);
    // Home is busy in a job of its own while the call waits in its queue;
    // then, still in that job, it enters foreign code.
    home.queue(move || {
        held.wait();
        // SAFETY: on home.
        unsafe { guatiao_gate_enter(gate as *mut Gate) };
        thread::sleep(Duration::from_millis(300));
    });
    let caller = thread::spawn(move || {
        let start = Instant::now();
        (ints_from(f, 9).0, start.elapsed())
    });
    thread::sleep(Duration::from_millis(100));
    release.wait();
    let (status, took) = caller.join().unwrap();
    assert_eq!(status, BUSY);
    assert!(
        took < Duration::from_secs(5),
        "refused when home entered, not after the timeout: {took:?}"
    );
    home.on(move || {
        // SAFETY: on home.
        unsafe { guatiao_gate_leave(gate as *mut Gate) };
    });
    // The call given up on reached home and was only freed.
    home.settle();
}

#[test]
fn a_call_home_does_not_take_in_time_is_refused_and_later_touches_nothing() {
    let home = Home::new(100);
    let (counter, ctx) = Counter::leak();
    let f: SlowFn = home.wrap(slow as *mut c_void, "u(pp)");
    let dv: DestroyInstanceFn = home.wrap(destroy_instance as *mut c_void, "v(pp)");
    let release = Arc::new(Barrier::new(2));
    let held = Arc::clone(&release);
    home.queue(move || {
        held.wait();
    });
    // The caller's out slot outlives the call, so a late write would show.
    let out: &'static mut usize = Box::leak(Box::new(0xdead));
    let out_at = out as *mut usize as usize;
    let (status, took) = foreign(move || {
        let start = Instant::now();
        // SAFETY: a function of `u(pp)`.
        let status = unsafe { f(core::ptr::null_mut(), out_at as *mut usize) };
        (status, start.elapsed())
    });
    assert_eq!(status, BUSY);
    assert!(
        took >= Duration::from_millis(100) && took < Duration::from_secs(5),
        "{took:?}"
    );
    let took = foreign(move || {
        let start = Instant::now();
        // SAFETY: a function of `v(pp)` over a counter.
        unsafe { dv(ctx as *mut c_void, core::ptr::without_provenance_mut(1)) };
        start.elapsed()
    });
    assert!(took >= Duration::from_millis(100), "{took:?}");
    release.wait();
    home.settle();
    // SAFETY: the slot leaked above, written by no one since.
    assert_eq!(
        unsafe { *(out_at as *const usize) },
        0xdead,
        "a call given up on wrote nothing"
    );
    assert_eq!(counter.count(), 0, "a void call given up on is dropped");
}

#[test]
fn a_call_home_has_taken_is_waited_for_to_its_end() {
    let home = Home::new(50);
    let f: SlowFn = home.wrap(slow as *mut c_void, "u(pp)");
    let (status, answer) = foreign(move || {
        let mut out = 0usize;
        // SAFETY: a function of `u(pp)`: home takes 300 ms to answer.
        let status = unsafe { f(300 as *mut c_void, &mut out) };
        (status, out)
    });
    assert_eq!(status, 0);
    assert_eq!(answer, 301);
}

#[test]
fn close_refuses_waiting_callers_and_every_later_call() {
    let home = Home::new(60_000);
    let f: IntsFn = home.wrap(ints as *mut c_void, INTS);
    let b: BoolFn = home.wrap(answers_bool as *mut c_void, "b(pa)");
    let (destroyed, dctx) = Counter::leak();
    let d: DestroyFn = home.wrap(destroy as *mut c_void, "v(p)");
    let gate = home.gate;
    let release = Arc::new(Barrier::new(2));
    let held = Arc::clone(&release);
    home.queue(move || {
        held.wait();
    });
    let callers: Vec<_> = (0..4)
        .map(|i| {
            thread::spawn(move || {
                let start = Instant::now();
                let (status, _) = ints_from(f, i);
                (status, start.elapsed())
            })
        })
        .collect();
    thread::sleep(Duration::from_millis(100));
    // SAFETY: a gate from `guatiao_gate_new`.
    unsafe { guatiao_gate_close(gate as *mut Gate) };
    for caller in callers {
        let (status, took) = caller.join().unwrap();
        assert_eq!(status, BUSY);
        assert!(took < Duration::from_secs(10), "{took:?}");
    }
    let posted = home.posted();
    let later = foreign(move || {
        // SAFETY: functions of their signatures.
        unsafe {
            d(dctx as *mut c_void);
            (ints_from(f, 1).0, b(core::ptr::null_mut(), u8::MAX))
        }
    });
    assert_eq!(later, (BUSY, false));
    assert_eq!(home.posted(), posted, "nothing is posted once closed");
    release.wait();
    // On home itself a closed gate refuses too.
    let on_home = home.on(move || ints_from(f, 1).0);
    assert_eq!(on_home, BUSY);
    home.settle();
    assert_eq!(destroyed.count(), 0);
}

#[test]
fn eight_threads_make_ten_thousand_calls_each() {
    let home = Home::new(10_000);
    let f: IntsFn = home.wrap(ints as *mut c_void, INTS);
    let b: BoolFn = home.wrap(answers_bool as *mut c_void, "b(pa)");
    let home_id = home.id;
    let threads: Vec<_> = (0..8usize)
        .map(|t| {
            thread::spawn(move || {
                for i in 0..10_000usize {
                    let ctx = t << 32 | i;
                    let (status, seen) = ints_from(f, ctx);
                    assert_eq!(status, u32::MAX - 1, "thread {t} call {i}");
                    expect_ints(seen, ctx, false, home_id);
                    if i % 100 == 0 {
                        let flag = if i % 200 == 0 { u8::MAX } else { 1 };
                        // SAFETY: a function of `b(pa)`, counting nothing.
                        assert_eq!(unsafe { b(core::ptr::null_mut(), flag) }, flag == u8::MAX);
                    }
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
}

#[test]
fn null_and_malformed_are_refused_with_null() {
    unsafe extern "C" fn nobody() -> *mut c_void {
        core::ptr::null_mut()
    }
    unsafe extern "C" fn post(_: *mut GateCall) {}
    // SAFETY: each argument is NULL or callable from any thread.
    unsafe {
        assert!(guatiao_gate_new(None, Some(post), 1, 1).is_null());
        assert!(guatiao_gate_new(Some(current), None, 1, 1).is_null());
        assert!(guatiao_gate_new(Some(nobody), Some(post), 1, 1).is_null());
    }
    let home = Home::new(1_000);
    for bad in [
        "", "u", "u(", "x(p)", "u(p", "u(p))", "u({})", "u(q)", "u(p) ",
    ] {
        // SAFETY: a valid gate and target; the signature is what is tested.
        let f = unsafe { guatiao_gate_wrap(home.gate(), ints as *mut c_void, Str::new(bad)) };
        assert!(f.is_null(), "{bad:?}");
    }
    // SAFETY: NULL gate, NULL target, and a view of nothing.
    unsafe {
        assert!(
            guatiao_gate_wrap(core::ptr::null_mut(), ints as *mut c_void, Str::new("u()"))
                .is_null()
        );
        assert!(guatiao_gate_wrap(home.gate(), core::ptr::null_mut(), Str::new("u()")).is_null());
        assert!(
            guatiao_gate_wrap(
                home.gate(),
                ints as *mut c_void,
                Str::from_raw_parts(core::ptr::null(), 3)
            )
            .is_null()
        );
        guatiao_gate_enter(core::ptr::null_mut());
        guatiao_gate_leave(core::ptr::null_mut());
        guatiao_gate_close(core::ptr::null_mut());
        guatiao_gate_run(core::ptr::null_mut());
    }
}
