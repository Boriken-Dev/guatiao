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

        pub(super) fn run(&mut self, job: Job) -> Panic {
            match self.0.resume(job) {
                CoroutineResult::Yield(panic) => panic,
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
        ConvertFiberToThread, ConvertThreadToFiber, CreateFiber, DeleteFiber, IsThreadAFiber,
        SwitchToFiber,
    };

    use super::{Job, Panic, SEGMENT};

    /// What the fiber and its thread hand each other, at an address that
    /// does not move.
    struct Exchange {
        job: Cell<Option<Job>>,
        panic: Cell<Panic>,
        /// The fiber the thread runs on, which the segment switches back to.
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
            // SAFETY: `parent` is the thread's own fiber, set by `new`.
            unsafe { SwitchToFiber(exchange.parent.get()) };
        }
    }

    impl Segment {
        /// `None` when the thread already runs on a fiber that is not
        /// this module's (one it cannot switch back to by name), or the
        /// system will not make one.
        pub(super) fn new() -> Option<Segment> {
            // SAFETY: plain calls on the current thread.
            if unsafe { IsThreadAFiber() } != 0 {
                return None;
            }
            // SAFETY: as above; the thread stays a fiber until `Drop`.
            let parent = unsafe { ConvertThreadToFiber(core::ptr::null()) };
            if parent.is_null() {
                return None;
            }
            let exchange = Box::new(Exchange {
                job: Cell::new(None),
                panic: Cell::new(None),
                parent: Cell::new(parent),
            });
            let data: *const Exchange = &*exchange;
            // SAFETY: `serve` is a fiber's entry point, and `data` stays
            // valid for the fiber's life.
            let fiber = unsafe { CreateFiber(SEGMENT, Some(serve), data.cast()) };
            if fiber.is_null() {
                // SAFETY: undoes the conversion above.
                unsafe { ConvertFiberToThread() };
                return None;
            }
            Some(Segment { fiber, exchange })
        }

        pub(super) fn run(&mut self, job: Job) -> Panic {
            self.exchange.job.set(Some(job));
            // SAFETY: the fiber is suspended in `serve`, and switches back
            // to this thread's fiber once the job is done.
            unsafe { SwitchToFiber(self.fiber) };
            self.exchange.panic.take()
        }
    }

    impl Drop for Segment {
        fn drop(&mut self) {
            // SAFETY: the fiber is suspended, never running; and this runs
            // on the thread that converted itself, which it makes a thread
            // again.
            unsafe {
                DeleteFiber(self.fiber);
                ConvertFiberToThread();
            }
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
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.is_none() {
            *kept = Segment::new();
        }
        let Some(segment) = kept.as_mut() else {
            return stacker::grow(SEGMENT, f);
        };
        let mut f = Some(f);
        let mut out = None;
        let mut run = || out = Some((f.take().expect("run once"))());
        let erased: *mut (dyn FnMut() + '_) = &mut run;
        // SAFETY: only the lifetime is erased; the job is finished when
        // `run` returns, before `run` and what it borrows go.
        let erased: *mut (dyn FnMut() + 'static) = unsafe { core::mem::transmute(erased) };
        ON_SEGMENT.set(true);
        let panic = segment.run(Job(erased));
        ON_SEGMENT.set(false);
        match panic {
            None => out.expect("the job ran"),
            Some(panic) => resume_unwind(panic),
        }
    })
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
                let pad = [n as u8; 1024];
                if n == 0 {
                    return pad[0] as usize;
                }
                deep(n - 1) + usize::from(pad[n % 1024] != n as u8)
            }
            assert_eq!(with_stack(|| deep(900)), 0);
        });
    }
}
