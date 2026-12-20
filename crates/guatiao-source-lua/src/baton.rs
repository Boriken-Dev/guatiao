// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which thread runs a Lua state.
//!
//! A state runs on one thread at a time, and only the thread that owns it
//! runs it by itself. While that thread is inside a call to a provider it
//! is blocked, running no Lua, so a thread the provider calls back from can
//! run the state in its place for as long as the table it was handed
//! takes, and hand it back. A call that comes when no thread of the state
//! is inside a call has nobody to wait for and is refused at once.

#![allow(unsafe_code)]

use alloc::sync::Arc;
use core::time::Duration;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, ThreadId};

/// How long a call waits for the state while another thread runs it for
/// a call of its own, before it is refused.
const PATIENCE: Duration = Duration::from_secs(5);

/// A value of a Lua state, kept where any thread reaches it and used only
/// by the thread that holds the state's [`Baton`].
pub(crate) struct OnBaton<T>(pub(crate) T);

// SAFETY: a value of a Lua state is touched only by the thread running that
// state, and a thread runs it only while it holds the baton, which passes
// between threads through a mutex.
unsafe impl<T> Send for OnBaton<T> {}

/// Where a state's running stands.
struct Running {
    /// The thread that runs the state now, or ran it last.
    runner: ThreadId,
    /// Whether `runner` is inside a call to a provider and runs no Lua.
    blocked: bool,
    /// How many calls to providers are open, whichever thread made them.
    open: usize,
}

/// Why a call could not be served.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Refused {
    /// No thread of the state is inside a call: nothing will return control
    /// to it soon.
    Idle,
    /// Another thread has run the state for longer than a call waits.
    Busy,
}

impl Refused {
    pub(crate) fn words(self) -> String {
        match self {
            Refused::Idle => "a Lua object is called only while its interpreter is inside a \
                              call to a provider, and it is not in one"
                .to_string(),
            Refused::Busy => format!(
                "the Lua interpreter ran another call for more than {} seconds",
                PATIENCE.as_secs()
            ),
        }
    }
}

/// The right to run one Lua state.
pub(crate) struct Baton {
    running: Mutex<Running>,
    moved: Condvar,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Baton {
    /// A state owned by the thread that makes it.
    pub(crate) fn new() -> Baton {
        Baton {
            running: Mutex::new(Running {
                runner: thread::current().id(),
                blocked: false,
                open: 0,
            }),
            moved: Condvar::new(),
        }
    }

    /// The calling thread is about to call a provider: it runs no Lua until
    /// the guard drops, which waits for a thread running the state in the
    /// meantime to hand it back.
    pub(crate) fn outgoing(self: &Arc<Baton>) -> Outgoing {
        let mut running = locked(&self.running);
        running.runner = thread::current().id();
        running.blocked = true;
        running.open += 1;
        Outgoing {
            baton: Arc::clone(self),
        }
    }

    /// Takes the state to run a call made from another thread, or from this
    /// one while it is inside a call, and gives it back when the guard
    /// drops. `patient` waits for a thread running another such call.
    pub(crate) fn serve(&self, patient: bool) -> Result<Serving<'_>, Refused> {
        let me = thread::current().id();
        let mut running = locked(&self.running);
        let deadline = std::time::Instant::now() + PATIENCE;
        loop {
            if running.runner == me || running.blocked {
                let before = (running.runner, running.blocked);
                running.runner = me;
                running.blocked = false;
                return Ok(Serving {
                    baton: self,
                    before,
                });
            }
            if running.open == 0 {
                return Err(Refused::Idle);
            }
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if !patient || left.is_zero() {
                return Err(Refused::Busy);
            }
            running = self
                .moved
                .wait_timeout(running, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}

/// A call to a provider is open on this thread.
pub(crate) struct Outgoing {
    baton: Arc<Baton>,
}

impl Drop for Outgoing {
    fn drop(&mut self) {
        let me = thread::current().id();
        let mut running = locked(&self.baton.running);
        while running.runner != me {
            running = self
                .baton
                .moved
                .wait(running)
                .unwrap_or_else(PoisonError::into_inner);
        }
        running.blocked = false;
        running.open -= 1;
        self.baton.moved.notify_all();
    }
}

/// This thread runs the state for a call made to one of its tables.
pub(crate) struct Serving<'a> {
    baton: &'a Baton,
    before: (ThreadId, bool),
}

impl Drop for Serving<'_> {
    fn drop(&mut self) {
        let mut running = locked(&self.baton.running);
        (running.runner, running.blocked) = self.before;
        self.baton.moved.notify_all();
    }
}
