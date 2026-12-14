// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The stack a guest is entered on. wasmtime bounds a guest's frames from
//! where it is entered, so a caller with too little stack left would
//! overflow the native stack, not trap: such an entry runs on a segment of
//! its own. A thread keeps the segment it first needed (a coroutine's
//! stack, a fiber on Windows, freed when the thread ends), since making and
//! unmaking one on every call cost ten times the call on a thread of 1 MiB
//! or less.

use core::any::Any;
use core::cell::{Cell, RefCell};
use core::panic::AssertUnwindSafe;
use std::panic::{catch_unwind, resume_unwind};

/// The deepest a guest's own frames go: wasmtime's `max_wasm_stack`.
pub(crate) const WASM_STACK: usize = 512 << 10;
/// What the host code a guest's imports run, below its frames, may use.
const HOST_STACK: usize = 512 << 10;
/// The stack an entry runs on when its caller's has too little left.
const SEGMENT: usize = 4 << 20;

/// A closure on the stack of the call waiting for it, run on the segment.
struct Job(*mut (dyn FnMut() + 'static));

impl Job {
    /// Runs the closure, answering what it panicked with.
    ///
    /// # Safety
    ///
    /// The closure is alive and not run elsewhere meanwhile.
    unsafe fn run(&self) -> Panic {
        // SAFETY: the caller's contract.
        catch_unwind(AssertUnwindSafe(|| unsafe { (*self.0)() })).err()
    }
}

/// What a job panicked with, if it did.
type Panic = Option<Box<dyn Any + Send>>;

#[cfg(not(windows))]
mod backend {
    use corosensei::stack::DefaultStack;
    use corosensei::{Coroutine, CoroutineResult};

    use super::{Job, Panic, SEGMENT};

    /// A coroutine looping: run the job it is resumed with, yield what it
    /// panicked with.
    pub(super) struct Segment(Coroutine<Job, Panic, (), DefaultStack>);

    impl Segment {
        pub(super) fn new() -> Option<Segment> {
            let stack = DefaultStack::new(SEGMENT).ok()?;
            Some(Segment(Coroutine::with_stack(
                stack,
                |yielder, mut job: Job| {
                    loop {
                        // SAFETY: `job` points into the frame of the call
                        // that resumed this coroutine, which waits for it
                        // to yield.
                        let panic = unsafe { job.run() };
                        job = yielder.suspend(panic);
                    }
                },
            )))
        }

        /// What the job panicked with; never refuses.
        pub(super) fn run(&mut self, job: Job) -> Result<Panic, Job> {
            match self.0.resume(job) {
                CoroutineResult::Yield(panic) => Ok(panic),
                CoroutineResult::Return(()) => unreachable!("the segment loops"),
            }
        }
    }
}

#[cfg(windows)]
mod backend {
    use core::cell::Cell;
    use core::ffi::c_void;

    use windows_sys::Win32::System::Threading::{
        ConvertFiberToThread, ConvertThreadToFiber, CreateFiberEx, DeleteFiber, IsThreadAFiber,
        SwitchToFiber,
    };

    use super::{Job, Panic, SEGMENT};

    /// What a fiber commits at first; it grows to `SEGMENT` as it is used,
    /// as a thread's stack does.
    const COMMIT: usize = 64 << 10;

    /// What the fiber and its thread hand each other, at an address that
    /// does not move.
    struct Exchange {
        job: Cell<Option<Job>>,
        panic: Cell<Panic>,
        /// The fiber the thread runs on for the call under way, which the
        /// segment switches back to.
        parent: Cell<*mut c_void>,
    }

    /// A fiber looping: run the job it is switched to with, switch back.
    pub(super) struct Segment {
        fiber: *mut c_void,
        exchange: Box<Exchange>,
    }

    unsafe extern "system" fn serve(data: *mut c_void) {
        // SAFETY: `data` is the `Exchange` its `Segment` owns, which
        // outlives the fiber (`Drop` deletes the fiber first).
        let exchange = unsafe { &*data.cast::<Exchange>() };
        loop {
            let job = exchange.job.take().expect("switched to with a job");
            // SAFETY: the job's closure is alive: its call waits in
            // `run` for the switch back.
            exchange.panic.set(unsafe { job.run() });
            // SAFETY: `parent` is the fiber that switched here, set by
            // `run` for this call.
            unsafe { SwitchToFiber(exchange.parent.get()) };
        }
    }

    impl Segment {
        /// `None` when the system will not make a fiber.
        pub(super) fn new() -> Option<Segment> {
            let exchange = Box::new(Exchange {
                job: Cell::new(None),
                panic: Cell::new(None),
                parent: Cell::new(core::ptr::null_mut()),
            });
            let data: *const Exchange = &*exchange;
            // SAFETY: `serve` is a fiber's entry point, and `data` stays
            // valid for the fiber's life.
            let fiber = unsafe { CreateFiberEx(COMMIT, SEGMENT, 0, Some(serve), data.cast()) };
            if fiber.is_null() {
                return None;
            }
            Some(Segment { fiber, exchange })
        }

        /// Runs `job` on the fiber. A thread is a fiber only while this
        /// runs, the way stacker makes one: when it already is one (the
        /// host's, or a stacker segment's), the fiber to switch back to
        /// cannot be named from here, and the job comes back unrun.
        pub(super) fn run(&mut self, job: Job) -> Result<Panic, Job> {
            // SAFETY: plain calls on the current thread.
            if unsafe { IsThreadAFiber() } != 0 {
                return Err(job);
            }
            // SAFETY: as above; undone below, before this returns.
            let parent = unsafe { ConvertThreadToFiber(core::ptr::null()) };
            if parent.is_null() {
                return Err(job);
            }
            self.exchange.parent.set(parent);
            self.exchange.job.set(Some(job));
            // SAFETY: the fiber is suspended in `serve`, and switches back
            // to the fiber this thread now is once the job is done.
            unsafe { SwitchToFiber(self.fiber) };
            // SAFETY: the thread is the fiber this call made it.
            unsafe { ConvertFiberToThread() };
            Ok(self.exchange.panic.take())
        }
    }

    impl Drop for Segment {
        fn drop(&mut self) {
            // SAFETY: the fiber is suspended, never running.
            unsafe { DeleteFiber(self.fiber) };
        }
    }
}

use backend::Segment;

thread_local! {
    /// This thread's segment, made by the first entry that needed one.
    static KEPT: RefCell<Option<Segment>> = const { RefCell::new(None) };
    /// Whether this thread is running on its segment (or a fresh one
    /// under it): an entry then cannot ask how much stack is left, and
    /// takes a segment of its own.
    static ON_SEGMENT: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f`, which enters a guest, where at least a guest's stack and the
/// host's below it are left: on the caller's stack, or on the thread's
/// segment. An entry on the segment (a host object a guest called, calling
/// a library) takes a fresh one, freed when it returns.
pub(crate) fn with_stack<R>(f: impl FnOnce() -> R) -> R {
    if ON_SEGMENT.get() {
        return stacker::grow(SEGMENT, f);
    }
    if stacker::remaining_stack().is_some_and(|left| left >= WASM_STACK + HOST_STACK) {
        return f();
    }
    on_segment(f)
}

fn on_segment<R>(f: impl FnOnce() -> R) -> R {
    let mut f = Some(f);
    let mut out = None;
    let mut run = || out = Some((f.take().expect("run once"))());
    let ran = KEPT.try_with(|kept| {
        // Unavailable while the thread's own values are being destroyed,
        // and while this segment is in use.
        let mut kept = kept.try_borrow_mut().ok()?;
        if kept.is_none() {
            *kept = Segment::new();
        }
        let segment = kept.as_mut()?;
        let erased: *mut (dyn FnMut() + '_) = &mut run;
        // SAFETY: only the lifetime is erased; the job is finished when
        // `Segment::run` returns, before `run` and what it borrows go.
        let erased: *mut (dyn FnMut() + 'static) = unsafe { core::mem::transmute(erased) };
        ON_SEGMENT.set(true);
        let answered = segment.run(Job(erased));
        ON_SEGMENT.set(false);
        // `Err`: not run, so the caller's own fallback below.
        answered.ok()
    });
    match ran {
        Ok(Some(None)) => {
            drop(run);
            out.expect("the job ran")
        }
        Ok(Some(Some(panic))) => resume_unwind(panic),
        // No segment to use now: a fresh one, freed when the job is done.
        Ok(None) | Err(_) => {
            stacker::grow(SEGMENT, run);
            out.expect("the job ran")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested(depth: u32) -> u32 {
        if depth == 0 {
            return 0;
        }
        with_stack(|| nested(depth - 1)) + 1
    }

    /// Runs `body` on a thread whose stack is too small for a guest.
    fn small(body: impl FnOnce() + Send + 'static) {
        std::thread::Builder::new()
            .stack_size(WASM_STACK)
            .spawn(body)
            .expect("spawned")
            .join()
            .expect("ran");
    }

    #[test]
    fn a_small_thread_keeps_one_segment_across_calls_and_reentries() {
        small(|| {
            // A thread asked for 512 KiB may be given a larger stack (glibc
            // reuses one it cached), which then needs no segment.
            let needs = stacker::remaining_stack().is_none_or(|n| n < WASM_STACK + HOST_STACK);
            for _ in 0..3 {
                assert_eq!(nested(3), 3);
            }
            assert_eq!(KEPT.with(|k| k.borrow().is_some()), needs);
            assert!(!ON_SEGMENT.get());
        });
    }

    #[test]
    fn a_panic_on_the_segment_reaches_the_caller_and_the_segment_still_serves() {
        small(|| {
            let panicked = catch_unwind(|| with_stack(|| panic!("on the segment")));
            assert!(panicked.is_err());
            assert!(!ON_SEGMENT.get());
            assert_eq!(with_stack(|| 7), 7);
        });
    }

    #[test]
    fn a_segment_holds_what_a_guest_needs_below_it() {
        small(|| {
            // Close to the stack the segment promises: a guest's frames
            // and the host's below them.
            fn deep(n: usize) -> usize {
                let pad = core::hint::black_box([n as u8; 1024]);
                if n == 0 {
                    return pad[0] as usize;
                }
                deep(n - 1) + usize::from(pad[n % 1024] != n as u8)
            }
            assert_eq!(with_stack(|| deep(900)), 0);
        });
    }

    /// A caller's own stack growth, stacker's, runs between two entries and
    /// around one: the entry inside it must come back to the fiber it left.
    #[test]
    fn an_entry_made_inside_stackers_segment_returns_to_it() {
        small(|| {
            assert_eq!(with_stack(|| 1), 1);
            let inside = stacker::grow(256 << 10, || with_stack(|| 5));
            assert_eq!(inside, 5);
            assert_eq!(with_stack(|| 6), 6);
            assert!(
                KEPT.with(|k| k.try_borrow_mut().is_ok()),
                "not left borrowed"
            );
        });
    }

    /// An entry from a thread-local's destructor, run after this module's
    /// own has gone, takes a fresh segment instead of panicking.
    #[test]
    fn an_entry_from_a_thread_local_destructor_after_ours_still_runs() {
        use core::sync::atomic::{AtomicBool, Ordering};

        static ENTERED: AtomicBool = AtomicBool::new(false);

        struct Late;
        impl Drop for Late {
            fn drop(&mut self) {
                ENTERED.store(with_stack(|| true), Ordering::SeqCst);
            }
        }
        thread_local! { static LATE: Late = const { Late }; }

        small(|| {
            // Registered first, so destroyed after `KEPT`, which the entry
            // below makes.
            LATE.with(|_| ());
            assert_eq!(with_stack(|| 1), 1);
        });
        assert!(ENTERED.load(Ordering::SeqCst));
    }

    /// A host may make its own thread a fiber after a guest was entered.
    #[cfg(windows)]
    #[test]
    fn a_host_can_still_make_the_thread_a_fiber_after_an_entry() {
        use windows_sys::Win32::System::Threading::{
            ConvertFiberToThread, ConvertThreadToFiber, IsThreadAFiber,
        };

        small(|| {
            assert_eq!(with_stack(|| 1), 1);
            // SAFETY: plain calls on this thread.
            unsafe {
                assert_eq!(IsThreadAFiber(), 0, "left as a thread");
                assert!(!ConvertThreadToFiber(core::ptr::null()).is_null());
            }
            // Now the host's fiber: the entry falls back to a fresh segment.
            assert_eq!(with_stack(|| 2), 2);
            // SAFETY: undoes the conversion above.
            unsafe { ConvertFiberToThread() };
        });
    }
}
