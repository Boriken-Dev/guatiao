// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A gate: a function pointer that only one thread, its *home*, may call
//! (a Dart isolate's callback, say), fronted by a function of the same C
//! signature that any thread may call.
//!
//! The front calls the target directly on home. Elsewhere it hands the
//! call to home through `post` and waits for home to run it with
//! [`guatiao_gate_run`]; it refuses once home has stayed inside one call
//! into foreign code ([`guatiao_gate_enter`]) for the grace the gate was
//! made with, since home could be waiting for the very thread that called;
//! and it refuses once home has not taken the call within the timeout, or
//! has gone ([`guatiao_gate_close`]). The C surface is
//! `include/guatiao_gate.h`.

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::{self, NonNull};
use core::sync::atomic::Ordering::SeqCst;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize};
use core::time::Duration;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use guatiao::library::kind::{CReturn, CType};
use guatiao::{Status, Str};
use libffi::middle::Cif;
use libffi::raw as ffi;

/// Who is running now: the gate's home is what it answers when the gate
/// is made.
type CurrentFn = unsafe extern "C" fn() -> *mut c_void;

/// Hands a call to home, from any thread, and returns at once.
type PostFn = unsafe extern "C" fn(call: *mut GateCall);

/// One gate per home: what every function it wraps reads. Made by
/// `guatiao_gate_new`; it lives as long as the process, since a function
/// it wrapped may be called at any time.
pub struct Gate {
    current: CurrentFn,
    post: PostFn,
    home: *mut c_void,
    timeout: Duration,
    /// How long home may stay inside one call out before a caller is refused.
    grace: Duration,
    /// How many times home has gone out, from not being out: which call out
    /// a caller sees.
    trips: AtomicU32,
    /// How deep home is in foreign code ([`guatiao_gate_enter`]).
    depth: AtomicU32,
    closed: AtomicBool,
    /// Callers waiting for an answer, for `enter` to wake.
    waiting: AtomicUsize,
    lock: Mutex<()>,
    wake: Condvar,
}

// SAFETY: `current` and `post` are callable from any thread (the
// contract of `guatiao_gate_new`); `home` is only compared.
unsafe impl Send for Gate {}
// SAFETY: as above; everything else is atomic or behind the lock.
unsafe impl Sync for Gate {}

/// One call handed to home: run, or only freed, by `guatiao_gate_run`.
pub struct GateCall {
    wrapped: &'static Wrapped,
    /// The caller's argument array and return buffer, valid while it
    /// waits: never read once it has given up.
    args: *mut *mut c_void,
    ret: *mut c_void,
    state: AtomicU8,
    /// A `void (void *)` call no one waits for carries its one argument.
    detached: Option<*mut c_void>,
}

/// Waiting for home to take it.
const PENDING: u8 = 0;
/// Home took it and is running it: the caller waits for the end.
const RUNNING: u8 = 1;
/// Home ran it: the caller frees it.
const DONE: u8 = 2;
/// The caller gave up before home took it: home frees it unrun.
const GIVEN_UP: u8 = 3;

/// What a wrapped function answers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Status,
    Bool,
    Nothing,
}

/// What one wrapped function reads: its gate, its target, and the call
/// interface of their shared signature. Kept for the process.
struct Wrapped {
    gate: &'static Gate,
    target: unsafe extern "C" fn(),
    cif: Cif,
    answer: Answer,
    /// Its signature is `v(p)`: posted, never waited for.
    detached: bool,
}

/// Nesting a signature allows: deeper is refused as malformed.
const MAX_DEPTH: usize = 8;

/// Reads `signature`: the return (`u`, `b`, `v`), then the arguments in
/// brackets. `None` for anything else.
fn parse(signature: &[u8]) -> Option<(Vec<CType>, CReturn)> {
    let (&first, rest) = signature.split_first()?;
    let returns = match first {
        b'u' => CReturn::Status,
        b'b' => CReturn::Bool,
        b'v' => CReturn::Nothing,
        _ => return None,
    };
    let (&b'(', mut rest) = rest.split_first()? else {
        return None;
    };
    let args = items(&mut rest, b')', 0)?;
    rest.is_empty().then_some((args, returns))
}

/// The types up to `close`, which it consumes.
fn items(input: &mut &[u8], close: u8, depth: usize) -> Option<Vec<CType>> {
    let mut out = Vec::new();
    loop {
        let (&c, rest) = input.split_first()?;
        *input = rest;
        out.push(match c {
            _ if c == close => return Some(out),
            b'p' => CType::Pointer,
            b'z' => CType::Usize,
            b'n' => CType::Isize,
            b'1' => CType::I8,
            b'2' => CType::I16,
            b'4' => CType::I32,
            b'8' => CType::I64,
            b'a' => CType::U8,
            b'c' => CType::U16,
            b'e' => CType::U32,
            b'g' => CType::U64,
            b'f' => CType::F32,
            b'd' => CType::F64,
            b'{' if depth < MAX_DEPTH => {
                let fields = items(input, b'}', depth + 1)?;
                if fields.is_empty() {
                    return None;
                }
                CType::Struct(fields)
            }
            _ => return None,
        });
    }
}

impl Gate {
    fn lock(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every wrapped function's body: the rules, in order.
    ///
    /// # Safety
    ///
    /// `ret` and `args` are libffi's for a call of `w`'s signature.
    unsafe fn pass(&'static self, w: &'static Wrapped, ret: *mut c_void, args: *mut *mut c_void) {
        let closed = self.closed.load(SeqCst);
        // SAFETY: `current` is callable from any thread.
        if !closed && unsafe { (self.current)() } == self.home {
            // SAFETY: the caller's own arguments, for the target's own
            // signature, on the one thread that may call it.
            unsafe { ffi::ffi_call(w.cif.as_raw_ptr(), Some(w.target), ret, args) };
            return;
        }
        if closed {
            // SAFETY: as this function's.
            return unsafe { refuse(w, ret) };
        }
        if w.detached {
            // SAFETY: the signature is `v(p)`: `args[0]` addresses a pointer.
            let arg = unsafe { args.read().cast::<*mut c_void>().read() };
            let call = Box::new(GateCall {
                wrapped: w,
                args: ptr::null_mut(),
                ret: ptr::null_mut(),
                state: AtomicU8::new(PENDING),
                detached: Some(arg),
            });
            let guard = self.lock();
            if self.closed.load(SeqCst) {
                return;
            }
            // SAFETY: `post` is callable from any thread; home frees it.
            unsafe { (self.post)(Box::into_raw(call)) };
            drop(guard);
            return;
        }
        // SAFETY: as this function's.
        unsafe { self.wait(w, ret, args) }
    }

    /// Posts the call and waits for home to run it, or gives up.
    ///
    /// # Safety
    ///
    /// As [`Gate::pass`].
    unsafe fn wait(&'static self, w: &'static Wrapped, ret: *mut c_void, args: *mut *mut c_void) {
        let answers = w.answer != Answer::Nothing;
        let deadline = Instant::now().checked_add(self.timeout);
        let call = Box::into_raw(Box::new(GateCall {
            wrapped: w,
            args,
            ret,
            state: AtomicU8::new(PENDING),
            detached: None,
        }));
        let mut guard = self.lock();
        self.waiting.fetch_add(1, SeqCst);
        if self.closed.load(SeqCst) {
            self.waiting.fetch_sub(1, SeqCst);
            drop(guard);
            // SAFETY: never posted, so this side owns it.
            drop(unsafe { Box::from_raw(call) });
            // SAFETY: as this function's.
            return unsafe { refuse(w, ret) };
        }
        // SAFETY: `post` is callable from any thread. Posting under the
        // lock means `close` cannot slip in between the check and the post.
        unsafe { (self.post)(call) };
        // The call out home was last seen inside, and since when.
        let mut out: Option<(u32, Instant)> = None;
        loop {
            // SAFETY: alive until this side frees it below, or gives it up.
            let state = unsafe { &(*call).state };
            match state.load(SeqCst) {
                DONE => break,
                PENDING => {
                    let now = Instant::now();
                    // `None` waits without end: a timeout past the clock's.
                    let mut left = deadline.map(|d| d.saturating_duration_since(now));
                    if answers && self.depth.load(SeqCst) > 0 {
                        let trip = self.trips.load(SeqCst);
                        let since = match out {
                            Some((seen, since)) if seen == trip => since,
                            _ => now,
                        };
                        out = Some((trip, since));
                        let grace = self.grace.saturating_sub(now.duration_since(since));
                        left = Some(left.map_or(grace, |left| left.min(grace)));
                    } else {
                        out = None;
                    }
                    if self.closed.load(SeqCst) || left == Some(Duration::ZERO) {
                        if state
                            .compare_exchange(PENDING, GIVEN_UP, SeqCst, SeqCst)
                            .is_ok()
                        {
                            // Home frees it whenever it runs it.
                            self.waiting.fetch_sub(1, SeqCst);
                            drop(guard);
                            // SAFETY: as this function's.
                            return unsafe { refuse(w, ret) };
                        }
                        continue;
                    }
                    guard = match left {
                        Some(left) => {
                            self.wake
                                .wait_timeout(guard, left)
                                .unwrap_or_else(PoisonError::into_inner)
                                .0
                        }
                        None => self
                            .wake
                            .wait(guard)
                            .unwrap_or_else(PoisonError::into_inner),
                    };
                }
                // Taken: it reads this caller's memory, so it is waited for.
                _ => {
                    guard = self
                        .wake
                        .wait(guard)
                        .unwrap_or_else(PoisonError::into_inner)
                }
            }
        }
        self.waiting.fetch_sub(1, SeqCst);
        drop(guard);
        // SAFETY: done, and home touches it no more once it marked it so
        // under the lock this side has since held.
        drop(unsafe { Box::from_raw(call) });
    }
}

/// What a refused call answers: `GUATIAO_ERR_BUSY` for a status, `false`
/// for a `bool`, nothing for `void`.
///
/// # Safety
///
/// `ret` is libffi's return buffer for `w`'s signature.
unsafe fn refuse(w: &Wrapped, ret: *mut c_void) {
    // libffi takes an integer return widened to `ffi_arg`, a word.
    let word = match w.answer {
        Answer::Status => u32::from(Status::GUATIAO_ERR_BUSY) as usize,
        Answer::Bool => 0,
        Answer::Nothing => return,
    };
    // SAFETY: the caller's contract.
    unsafe { ret.cast::<usize>().write(word) };
}

/// Every wrapped function's entry: the data is its [`Wrapped`].
unsafe extern "C" fn on_call(
    _cif: *mut ffi::ffi_cif,
    ret: *mut c_void,
    args: *mut *mut c_void,
    data: *mut c_void,
) {
    // SAFETY: the `Wrapped` this closure was prepared with, kept for the
    // process.
    let w: &'static Wrapped = unsafe { &*data.cast::<Wrapped>() };
    // SAFETY: libffi's buffers for this closure's own signature.
    unsafe { w.gate.pass(w, ret, args) }
}

/// Makes a gate whose home is whoever `current` says is running now.
///
/// `current` is called on every call of a wrapped function, from any
/// thread, and answers who is running there (a Dart embedder passes
/// `Dart_CurrentIsolate`); its answer here is home, and must not be null.
/// `post` hands a call to home from any thread and returns at once, never
/// running it itself; home then runs it with `guatiao_gate_run`, on its
/// own thread. `timeout_ms` is the longest a caller waits for home to take
/// a call before it is refused. `grace_ms` is how long home may stay inside
/// one call into foreign code (`guatiao_gate_enter`) before a caller that
/// wants an answer is refused: long enough for the ordinary call out, and
/// what a call costs when home is waiting for the caller's own thread. Zero
/// refuses at once.
///
/// Answers NULL when `current` or `post` is NULL, or `current` answers
/// NULL. A gate lives as long as the process: close it when home goes.
///
/// # Safety
///
/// `current` and `post` are callable from any thread, for as long as the
/// process runs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guatiao_gate_new(
    current: Option<unsafe extern "C" fn() -> *mut c_void>,
    post: Option<unsafe extern "C" fn(call: *mut GateCall)>,
    timeout_ms: u32,
    grace_ms: u32,
) -> *mut Gate {
    let (Some(current), Some(post)) = (current, post) else {
        return ptr::null_mut();
    };
    // SAFETY: the caller's contract.
    let home = unsafe { current() };
    if home.is_null() {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(Gate {
        current,
        post,
        home,
        timeout: Duration::from_millis(u64::from(timeout_ms)),
        grace: Duration::from_millis(u64::from(grace_ms)),
        trips: AtomicU32::new(0),
        depth: AtomicU32::new(0),
        closed: AtomicBool::new(false),
        waiting: AtomicUsize::new(0),
        lock: Mutex::new(()),
        wake: Condvar::new(),
    }))
}

/// A function of `signature` that runs `target` at home: directly when
/// called on home, else as the rules in this header say. It lives as long
/// as the process.
///
/// `signature` is the return, then the arguments in brackets. Returns: `u`
/// a `uint32_t` status, `b` a C `bool`, `v` nothing. Arguments: `p` a
/// pointer, `z` a `size_t`, `n` a `ptrdiff_t`, `1` `2` `4` `8` a signed
/// integer of so many bytes, `a` `c` `e` `g` an unsigned one of 1, 2, 4
/// and 8 bytes, `f` a `float`, `d` a `double`, `{...}` a struct passed by
/// value, its fields in order. A slot taking `ctx`, a `guatiao_str` and an
/// `out` is `u(p{pz}p)`.
///
/// Answers NULL for a NULL gate or target, or a signature it does not
/// read.
///
/// # Safety
///
/// `gate` is NULL or from `guatiao_gate_new`; `target` is NULL or a
/// function of `signature` that home may call for as long as the process
/// runs; `signature` views readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guatiao_gate_wrap(
    gate: *mut Gate,
    target: *mut c_void,
    signature: Str<'_>,
) -> *mut c_void {
    if gate.is_null() || target.is_null() || signature.ptr().is_null() {
        return ptr::null_mut();
    }
    let Some((args, returns)) = parse(<&[u8]>::from(signature)) else {
        return ptr::null_mut();
    };
    let Ok((cif, _)) = crate::interface(&args, returns) else {
        return ptr::null_mut();
    };
    let answer = match returns {
        CReturn::Status => Answer::Status,
        CReturn::Bool => Answer::Bool,
        _ => Answer::Nothing,
    };
    let detached = answer == Answer::Nothing && args == [CType::Pointer];
    // SAFETY: the caller's contract: a gate that lives for the process.
    let gate: &'static Gate = unsafe { &*gate };
    // SAFETY: non-null, and a function, by the caller's contract.
    let target = unsafe { core::mem::transmute::<*mut c_void, unsafe extern "C" fn()>(target) };
    let wrapped: &'static Wrapped = Box::leak(Box::new(Wrapped {
        gate,
        target,
        cif,
        answer,
        detached,
    }));
    let mut code: *mut c_void = ptr::null_mut();
    // SAFETY: allocates a closure and its code address, or answers null.
    let raw = unsafe { ffi::ffi_closure_alloc(size_of::<ffi::ffi_closure>(), &mut code) };
    if raw.is_null() || code.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: a closure just allocated; the interface and the data are kept
    // for the process, as the closure is.
    let status = unsafe {
        ffi::ffi_prep_closure_loc(
            raw.cast::<ffi::ffi_closure>(),
            wrapped.cif.as_raw_ptr(),
            Some(on_call),
            (wrapped as *const Wrapped).cast_mut().cast::<c_void>(),
            code,
        )
    };
    if status != ffi::ffi_status_FFI_OK {
        // SAFETY: from `ffi_closure_alloc`, never handed out.
        unsafe { ffi::ffi_closure_free(raw) };
        return ptr::null_mut();
    }
    code
}

/// Runs, on home, a call `post` handed it; a call its caller gave up on is
/// only freed. Each posted call is passed here once.
///
/// # Safety
///
/// `call` is NULL or one `post` was handed and not yet passed here, and
/// this runs on home.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guatiao_gate_run(call: *mut GateCall) {
    let Some(call) = NonNull::new(call) else {
        return;
    };
    // SAFETY: alive until freed here or by its caller, which waits for
    // `DONE` below before it does.
    let (wrapped, detached) = unsafe { (call.as_ref().wrapped, call.as_ref().detached) };
    if let Some(mut arg) = detached {
        let mut args = [(&raw mut arg).cast::<c_void>()];
        let mut ret = 0usize;
        // SAFETY: a `v(p)` call, on home, with its own copy of the pointer.
        unsafe {
            ffi::ffi_call(
                wrapped.cif.as_raw_ptr(),
                Some(wrapped.target),
                (&raw mut ret).cast::<c_void>(),
                args.as_mut_ptr(),
            );
        }
        // SAFETY: no one waits for a detached call: this side frees it.
        drop(unsafe { Box::from_raw(call.as_ptr()) });
        return;
    }
    // SAFETY: as above.
    let state = unsafe { &call.as_ref().state };
    if state
        .compare_exchange(PENDING, RUNNING, SeqCst, SeqCst)
        .is_err()
    {
        // SAFETY: given up: the caller left it to this side, untouched.
        drop(unsafe { Box::from_raw(call.as_ptr()) });
        return;
    }
    // SAFETY: taken: the caller waits, so its arguments and return buffer
    // are alive; on home, as the target needs.
    unsafe {
        ffi::ffi_call(
            wrapped.cif.as_raw_ptr(),
            Some(wrapped.target),
            call.as_ref().ret,
            call.as_ref().args,
        );
    }
    let gate = wrapped.gate;
    let guard = gate.lock();
    // The caller frees it once it holds the lock: nothing here touches it
    // after this store.
    state.store(DONE, SeqCst);
    gate.wake.notify_all();
    drop(guard);
}

/// Home is about to call foreign code: until the matching
/// `guatiao_gate_leave`, a call from another thread that answers something
/// waits no longer than the gate's grace, since home may be waiting for that
/// thread. Nests; a nested call out is part of the outermost one.
///
/// # Safety
///
/// `gate` is NULL or from `guatiao_gate_new`; called on home.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guatiao_gate_enter(gate: *mut Gate) {
    // SAFETY: the caller's contract.
    let Some(gate) = (unsafe { gate.as_ref() }) else {
        return;
    };
    if gate.depth.load(SeqCst) == 0 {
        // Home alone writes both, so nothing comes between.
        gate.trips.fetch_add(1, SeqCst);
    }
    gate.depth.fetch_add(1, SeqCst);
    if gate.waiting.load(SeqCst) != 0 {
        // Callers already waiting start counting the grace.
        let guard = gate.lock();
        gate.wake.notify_all();
        drop(guard);
    }
}

/// Home has returned from the foreign code `guatiao_gate_enter` announced.
///
/// # Safety
///
/// `gate` is NULL or from `guatiao_gate_new`; called on home.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guatiao_gate_leave(gate: *mut Gate) {
    // SAFETY: the caller's contract.
    if let Some(gate) = unsafe { gate.as_ref() } {
        let mut depth = gate.depth.load(SeqCst);
        while depth > 0 {
            match gate
                .depth
                .compare_exchange_weak(depth, depth - 1, SeqCst, SeqCst)
            {
                Ok(_) => break,
                Err(now) => depth = now,
            }
        }
    }
}

/// Home goes: callers waiting and every later call are refused, and
/// nothing is posted again. A posted call home never runs stays allocated.
///
/// # Safety
///
/// `gate` is NULL or from `guatiao_gate_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn guatiao_gate_close(gate: *mut Gate) {
    // SAFETY: the caller's contract.
    let Some(gate) = (unsafe { gate.as_ref() }) else {
        return;
    };
    let guard = gate.lock();
    gate.closed.store(true, SeqCst);
    gate.wake.notify_all();
    drop(guard);
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::{format, vec};

    #[test]
    fn signatures_read_as_the_types_they_name() {
        assert_eq!(
            parse(b"u(p{pz}p)"),
            Some((
                vec![
                    CType::Pointer,
                    CType::Struct(vec![CType::Pointer, CType::Usize]),
                    CType::Pointer
                ],
                CReturn::Status
            ))
        );
        assert_eq!(parse(b"v()"), Some((vec![], CReturn::Nothing)));
        assert_eq!(
            parse(b"b(12481aceg)"),
            Some((
                vec![
                    CType::I8,
                    CType::I16,
                    CType::I32,
                    CType::I64,
                    CType::I8,
                    CType::U8,
                    CType::U16,
                    CType::U32,
                    CType::U64
                ],
                CReturn::Bool
            ))
        );
        assert_eq!(
            parse(b"u(fdzn{{a}d})"),
            Some((
                vec![
                    CType::F32,
                    CType::F64,
                    CType::Usize,
                    CType::Isize,
                    CType::Struct(vec![CType::Struct(vec![CType::U8]), CType::F64])
                ],
                CReturn::Status
            ))
        );
    }

    #[test]
    fn anything_else_is_not_a_signature() {
        let deep = format!(
            "u({}a{})",
            "{".repeat(MAX_DEPTH + 1),
            "}".repeat(MAX_DEPTH + 1)
        );
        let deepest = format!("u({}a{})", "{".repeat(MAX_DEPTH), "}".repeat(MAX_DEPTH));
        assert!(parse(deepest.as_bytes()).is_some());
        for bad in [
            "", "u", "u(", "(p)", "x(p)", "U(p)", "u(p", "u(p))", "u(p)p", "u(q)", "u({})",
            "u({p)", "u(p})", "u( p)", "u(3)", "uu(p)", "u(u)", "u(v)", &deep,
        ] {
            assert_eq!(parse(bad.as_bytes()), None, "{bad:?}");
        }
        assert_eq!(parse(&[b'u', b'(', 0xff, b')']), None);
    }
}
