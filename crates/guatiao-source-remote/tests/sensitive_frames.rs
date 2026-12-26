// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A sensitive slot's answer crosses a link without a copy left in the
//! link's frames: this binary's global allocator looks at every block as it
//! is freed and counts those still holding the planted secret. The same
//! slot unmarked is the control, which shows the watcher sees the frames.
//!
//! A frame is read through the link's buffers on both peers, so the
//! secret is also taken from a frame large enough to be kept (64 KiB and
//! over) and from one small enough to be copied out of the reader's own.

extern crate alloc;

mod common;

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicUsize, Ordering};
use core::time::Duration;
use std::alloc::System;
use std::sync::{Mutex, MutexGuard};

use std::io;

use common::{Memory, host};
use guatiao::library::{ProviderError, Registry};
use guatiao::{Alloc, List, Status, Text, Value};
use guatiao_source_remote::protocol::Frame;
use guatiao_source_remote::transport::{Connect, Connection, FrameWrite, memory};
use guatiao_source_remote::{Kinds, LinkOptions, RemoteSource, Server, Trust};

const SECRET: &str = "hunter2-SECRET-token";

struct Watching;

/// Blocks freed while still holding [`SECRET`].
static SEEN: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every block comes from `System` with the layout it is released
// with. A block aligned to 1 is zeroed when allocated, so it holds only
// initialised bytes, and is read once, as it is released.
unsafe impl GlobalAlloc for Watching {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() && layout.align() == 1 {
            // SAFETY: a fresh block of `layout.size()` bytes.
            unsafe { p.write_bytes(0, layout.size()) };
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if layout.align() == 1 {
            // SAFETY: a live block of `layout.size()` bytes, zeroed when
            // allocated and written only as bytes.
            let block = unsafe { core::slice::from_raw_parts(ptr, layout.size()) };
            if block.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()) {
                SEEN.fetch_add(1, Ordering::SeqCst);
            }
        }
        // SAFETY: the caller's contract, passed on.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: Watching = Watching;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the provider answers: the secret repeated to at least `len` bytes,
/// as text the provider holds for the life of the process; none for 0.
fn answer(len: u32) -> &'static str {
    static KEPT: Mutex<Vec<(u32, &'static str)>> = Mutex::new(Vec::new());
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, text)) = kept.iter().find(|(n, _)| *n == len) {
        return text;
    }
    let text: &'static str = Box::leak(
        SECRET
            .repeat((len as usize).div_ceil(SECRET.len()))
            .into_boxed_str(),
    );
    kept.push((len, text));
    text
}

/// What the provider refuses with, quoting the secret.
const REFUSAL: &str = "refused hunter2-SECRET-token, and then a long explanation of why the token \nwas refused, padded to well past a hundred bytes so that a buffer built up a piece at a time grows more than once";

#[guatiao::kind(name = "vault_wire")]
pub trait Vault: Send + Sync {
    /// The secret, `len` bytes of it at least; a refusal quoting it for 0.
    #[sensitive]
    fn read(&self, len: u32) -> Result<Value, ProviderError>;
    /// Takes a secret and answers a plain word.
    #[sensitive]
    fn probe(&self, v: &Value) -> Result<Value, ProviderError>;
    /// Takes two secrets and answers a plain word.
    #[sensitive]
    fn pair(&self, a: &str, b: &str) -> Result<Value, ProviderError>;
    /// Fills a lent tree with secrets and answers a plain word.
    #[sensitive]
    fn fill(&self, tree: &mut Value) -> Result<Value, ProviderError>;
}

/// [`Vault`] with no slot marked.
#[guatiao::kind(name = "vault_wire_open")]
pub trait VaultOpen: Send + Sync {
    /// The secret, `len` bytes of it at least; a refusal quoting it for 0.
    fn read(&self, len: u32) -> Result<Value, ProviderError>;
    /// Takes a secret and answers a plain word.
    fn probe(&self, v: &Value) -> Result<Value, ProviderError>;
    /// Takes two secrets and answers a plain word.
    fn pair(&self, a: &str, b: &str) -> Result<Value, ProviderError>;
    /// Fills a lent tree with secrets and answers a plain word.
    fn fill(&self, tree: &mut Value) -> Result<Value, ProviderError>;
}

/// Twelve texts, each the secret.
fn secrets(alloc: Alloc) -> Value {
    let mut list = List::new_in(alloc);
    for _ in 0..12 {
        list.push_in(Text::new_in(alloc, SECRET).unwrap(), alloc)
            .unwrap();
    }
    list.into()
}

#[derive(Default, guatiao::Provider)]
#[provider(Vault, VaultOpen)]
struct Safe;

impl Vault for Safe {
    fn read(&self, len: u32) -> Result<Value, ProviderError> {
        <Safe as Vault>::read_in(self, len, Alloc::wiping())
    }

    fn read_in(&self, len: u32, alloc: Alloc) -> Result<Value, ProviderError> {
        if len == 0 {
            return Err(ProviderError::new(Status::GUATIAO_ERR_BAD_VALUE, REFUSAL));
        }
        if len == 1 {
            // Slow, so a caller with a short timeout has gone by the time
            // the answer is written.
            std::thread::sleep(Duration::from_millis(2500));
        }
        Ok(Text::new_in(alloc, answer(len))?.into())
    }

    fn probe(&self, _: &Value) -> Result<Value, ProviderError> {
        Ok(Text::new_in(Alloc::wiping(), "ok")?.into())
    }

    fn pair(&self, _: &str, _: &str) -> Result<Value, ProviderError> {
        Ok(Text::new_in(Alloc::wiping(), "ok")?.into())
    }

    fn fill(&self, tree: &mut Value) -> Result<Value, ProviderError> {
        *tree = secrets(Alloc::wiping());
        Ok(Text::new_in(Alloc::wiping(), "ok")?.into())
    }
}

impl VaultOpen for Safe {
    fn probe(&self, _: &Value) -> Result<Value, ProviderError> {
        Ok(Text::new("ok").into())
    }

    fn pair(&self, _: &str, _: &str) -> Result<Value, ProviderError> {
        Ok(Text::new("ok").into())
    }

    fn fill(&self, tree: &mut Value) -> Result<Value, ProviderError> {
        *tree = secrets(Alloc::rust());
        Ok(Text::new("ok").into())
    }

    fn read(&self, len: u32) -> Result<Value, ProviderError> {
        <Safe as VaultOpen>::read_in(self, len, Alloc::rust())
    }

    fn read_in(&self, len: u32, alloc: Alloc) -> Result<Value, ProviderError> {
        if len == 0 {
            return Err(ProviderError::new(Status::GUATIAO_ERR_BAD_VALUE, REFUSAL));
        }
        Ok(Text::new_in(alloc, answer(len))?.into())
    }
}

guatiao::local_providers!(id = "vault_wire", version = "1.0.0", providers = [Safe]);

fn linked() -> (Server, RemoteSource, Registry) {
    linked_within(Duration::from_secs(20))
}

fn linked_within(timeout: Duration) -> (Server, RemoteSource, Registry) {
    let mut registry = Registry::new("server", "1.0");
    registry
        .register_local("vault_wire", library)
        .expect("registers")
        .loaded()
        .expect("loaded");
    let server = Server::new(registry, Kinds::new(), LinkOptions::new(Trust::Local));
    let source = RemoteSource::new(
        Box::new(Memory(server.clone())),
        LinkOptions::new(Trust::Local).timeout(Some(timeout)),
    );
    let registry = host(&source);
    (server, source, registry)
}

/// Runs `call` and answers how many freed blocks held the secret, counted
/// once both peers' threads have let go of the frames: the count is read
/// until it has held still for a while.
fn seen_after(call: impl FnOnce()) -> usize {
    SEEN.store(0, Ordering::SeqCst);
    call();
    let mut last = usize::MAX;
    let mut still = 0;
    let started = std::time::Instant::now();
    while still < 4 && started.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(50));
        let now = SEEN.load(Ordering::SeqCst);
        still = if now == last { still + 1 } else { 0 };
        last = now;
    }
    last
}

/// Every size is called through a link nothing else has used, warmed only
/// by sensitive calls, so no pool of buffers an ordinary call filled stands
/// in.
fn sensitive_leaves_nothing(len: u32) {
    let _g = alone();
    let (_server, _source, registry) = linked();
    let vault = registry
        .offers::<dyn Vault>()
        .next()
        .expect("the remote vault is offered")
        .shared()
        .expect("a default instance");
    let open = registry
        .offers::<dyn VaultOpen>()
        .next()
        .expect("the remote open vault is offered")
        .shared()
        .expect("a default instance");
    let call = |vault: &dyn Vault| match vault.read(len) {
        Ok(read) => {
            assert!(read.is_sensitive());
            assert!(len > 0, "a refusal is expected for 0");
        }
        Err(e) => {
            assert_eq!(len, 0, "{e:?}");
            assert_eq!(e.status, Status::GUATIAO_ERR_BAD_VALUE);
            assert_eq!(e.message(), REFUSAL);
        }
    };
    // Warmed by sensitive calls alone, twice.
    call(&*vault);
    call(&*vault);
    let n = seen_after(|| call(&*vault));
    assert_eq!(n, 0, "len {len}: a sensitive call");

    // The control: the same call through the slot not marked.
    let control = seen_after(|| {
        let _ = open.read(len);
    });
    assert!(
        control >= 1,
        "len {len}: the watcher sees an ordinary slot's frames: {control}"
    );
}

#[test]
fn a_refusal_quoting_a_secret_leaves_nothing_in_the_links_frames() {
    sensitive_leaves_nothing(0);
}

#[test]
fn a_small_answer_leaves_nothing_in_the_links_frames() {
    sensitive_leaves_nothing(20);
}

#[test]
fn a_medium_answer_leaves_nothing_in_the_links_frames() {
    sensitive_leaves_nothing(2000);
}

#[test]
fn a_large_answer_leaves_nothing_in_the_links_frames() {
    sensitive_leaves_nothing(100_000);
}

/// What a sensitive slot is handed is a secret as much as what it answers:
/// the server holds the argument in the wiping allocator, not Rust's.
#[test]
fn a_secret_argument_leaves_nothing_on_the_server() {
    let _g = alone();
    let (_server, _source, registry) = linked();
    let vault = registry
        .offers::<dyn Vault>()
        .next()
        .expect("the remote vault is offered")
        .shared()
        .expect("a default instance");
    let open = registry
        .offers::<dyn VaultOpen>()
        .next()
        .expect("the remote open vault is offered")
        .shared()
        .expect("a default instance");
    // The caller's own copy lives in the wiping allocator, or is kept
    // outside the count.
    let secret: Value = Text::new_in(Alloc::wiping(), SECRET).unwrap().into();
    let plain: Value = Text::new(SECRET).into();
    drop(vault.probe(&secret).unwrap());
    let n = seen_after(|| drop(vault.probe(&secret).unwrap()));
    assert_eq!(n, 0, "a sensitive slot's argument");
    let control = seen_after(|| drop(open.probe(&plain).unwrap()));
    assert!(
        control >= 1,
        "an ordinary slot's argument is seen: {control}"
    );
}

/// A writer that does not pass CANCEL on, so the server answers a call its
/// caller has given up on.
struct NoCancel(Box<dyn FrameWrite>);

impl FrameWrite for NoCancel {
    fn write_frame(&mut self, frame: &[u8]) -> io::Result<()> {
        if let Ok(Frame::Cancel { .. }) = Frame::decode(&frame[4..], Alloc::rust()) {
            return Ok(());
        }
        self.0.write_frame(frame)
    }

    fn mark_secret(&mut self, secret: bool) {
        self.0.mark_secret(secret);
    }

    fn shutdown(&mut self) {
        self.0.shutdown();
    }
}

struct Deaf(Server);

impl Connect for Deaf {
    fn connect(&self) -> io::Result<Connection> {
        let (mut host, device) = memory::pair();
        let server = self.0.clone();
        std::thread::spawn(move || {
            let _ = server.serve(device);
        });
        host.writer = Box::new(NoCancel(host.writer));
        Ok(host)
    }

    fn describe(&self) -> String {
        "memory, deaf to cancelling".to_string()
    }
}

/// An answer that arrives after its caller gave up is a secret nobody is
/// left to use: it is overwritten, not dropped.
#[test]
fn a_late_answer_to_a_cancelled_call_leaves_nothing() {
    let _g = alone();
    let mut registry = Registry::new("server", "1.0");
    registry
        .register_local("vault_wire", library)
        .expect("registers")
        .loaded()
        .expect("loaded");
    let server = Server::new(registry, Kinds::new(), LinkOptions::new(Trust::Local));
    let source = RemoteSource::new(
        Box::new(Deaf(server)),
        // Room for the listing, too, on a busy machine.
        LinkOptions::new(Trust::Local).timeout(Some(Duration::from_millis(1000))),
    );
    let registry = host(&source);
    let vault = registry
        .offers::<dyn Vault>()
        .next()
        .expect("the remote vault is offered")
        .shared()
        .expect("a default instance");
    // Warmed by a quick sensitive call, so the link knows it carries secrets.
    drop(vault.read(20).unwrap());
    let n = seen_after(|| {
        let gone = vault.read(1).expect_err("it outlasts the timeout");
        assert_eq!(gone.status, Status::GUATIAO_ERR_GONE, "{gone:?}");
        // The provider answers 2.5 s after it was asked, and is heard.
        std::thread::sleep(Duration::from_millis(2500));
    });
    assert_eq!(n, 0);
}

/// Two secret arguments, each long enough that the second is appended to a
/// frame that must grow unless it was sized for both.
#[test]
fn several_secret_arguments_leave_nothing_in_the_call_frame() {
    let _g = alone();
    let (_server, _source, registry) = linked();
    let vault = registry
        .offers::<dyn Vault>()
        .next()
        .expect("the remote vault is offered")
        .shared()
        .expect("a default instance");
    let open = registry
        .offers::<dyn VaultOpen>()
        .next()
        .expect("the remote open vault is offered")
        .shared()
        .expect("a default instance");
    let (a, b) = (SECRET.repeat(15), SECRET.repeat(16));
    drop(vault.pair(&a, &b).unwrap());
    for _ in 0..3 {
        let n = seen_after(|| drop(vault.pair(&a, &b).unwrap()));
        assert_eq!(n, 0, "two secret arguments");
    }
    let control = seen_after(|| drop(open.pair(&a, &b).unwrap()));
    assert!(
        control >= 1,
        "an ordinary slot's arguments are seen: {control}"
    );
}

/// A lent tree is written back after the answer, so what the reply is
/// sized for includes it.
#[test]
fn a_lent_tree_written_back_leaves_nothing_in_the_reply() {
    let _g = alone();
    let (_server, _source, registry) = linked();
    let vault = registry
        .offers::<dyn Vault>()
        .next()
        .expect("the remote vault is offered")
        .shared()
        .expect("a default instance");
    let open = registry
        .offers::<dyn VaultOpen>()
        .next()
        .expect("the remote open vault is offered")
        .shared()
        .expect("a default instance");
    let mut tree: Value = Text::new_in(Alloc::wiping(), "empty").unwrap().into();
    drop(vault.fill(&mut tree).unwrap());
    for _ in 0..3 {
        let n = seen_after(|| drop(vault.fill(&mut tree).unwrap()));
        assert_eq!(n, 0, "a lent tree written back");
    }
    assert!(tree.is_sensitive());
    let mut plain: Value = Text::new("empty").into();
    let control = seen_after(|| drop(open.fill(&mut plain).unwrap()));
    assert!(
        control >= 1,
        "an ordinary slot's write-back is seen: {control}"
    );
}
