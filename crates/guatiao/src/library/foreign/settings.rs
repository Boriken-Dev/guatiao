// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! What a host decides about the loader. Every bound is here, and every
//! check is on by default, and the host may accept the case it names; only a
//! value that cannot work is refused.

#![forbid(unsafe_code)]

use alloc::string::String;
use alloc::vec::Vec;
use core::ops::BitOr;
use core::time::Duration;
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use super::elf::Elf;
use super::error::Error;
use super::helper::{self, DEFAULT_LD_SO, DEFAULT_NEEDED, VersionNeed};

/// The widest `mark_search`: one small page either side of the thread
/// pointer, past which nothing says memory is mapped.
const MARK_SEARCH_MAX: usize = 4096;

/// How the loader starts and behaves. Start from [`Settings::default`] and
/// change what the host needs.
///
/// A process has one loader, started with the first settings given; a later
/// [`Foreign::start`](super::Foreign::start) with settings that compare
/// unequal is [`Error::AlreadyStarted`]. Two settings are equal when every
/// field is, `ld_so` compared by the interpreter it names (`None` is the
/// architecture's usual path), every other field as written.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Settings {
    /// The dynamic linker to enter, and the interpreter the program it
    /// starts names: an absolute path. `None`: the architecture's usual one
    /// (`/lib64/ld-linux-x86-64.so.2` on x86_64, `/lib/ld-linux-aarch64.so.1`
    /// on aarch64).
    pub ld_so: Option<PathBuf>,
    /// Enter `ld_so` even when the name it gives itself (`DT_SONAME`) is not
    /// a dynamic linker's (`ld-linux*`, `ld64*`). Default false: such a file
    /// is [`Error::NotALinker`], since a shared library or a static program
    /// entered in its place runs its code on a thread with no C library
    /// set up.
    pub accept_any_ld_so: bool,
    /// The libraries the program `ld.so` starts names, in order. Default
    /// `libdl.so.2`, `libpthread.so.0`, `libc.so.6`: before glibc 2.34 the
    /// first two hold `dlopen` and `pthread_create`.
    pub needed: Vec<String>,
    /// How many workers run jobs from the start; at least 1. Default 2.
    pub workers: usize,
    /// How many there may be: a call finding every worker busy starts
    /// another until there are this many, then waits for one. Default 256.
    pub max_workers: usize,
    /// The stack of the thread `ld.so` starts on, which then starts the
    /// workers for the life of the process. Default 8 MiB, mapped lazily;
    /// `ld.so` itself needs some 8 KiB to start.
    pub bootstrap_stack: usize,
    /// The alignment of the stack pointer `ld.so` is entered with: a power
    /// of two, at least the 16 both ABIs require. Default 16.
    pub stack_alignment: usize,
    /// Each worker's stack. `None`: the foreign C library's default.
    pub worker_stack: Option<usize>,
    /// How many times a waiting side looks again before it sleeps on the
    /// futex. Default 2000: a quick call answers within the spin, an idle
    /// worker sleeps.
    pub spin: u32,
    /// How many bytes of a caller's stack a call carries to the other
    /// side: the arguments past those passed in registers. A multiple of
    /// 16. Default 256, room for 32 words of arguments on the stack. Every
    /// call copies this many, whatever the function takes: a function with
    /// more stack arguments than fit has the rest cut without notice, and
    /// for one with fewer, the host's own stack bytes beside its arguments
    /// reach library code.
    pub stack_arguments: usize,
    /// How many host threads may run calls the library makes into the host
    /// from threads of its own, at once; a call past them waits for one to
    /// finish, as does one when no more threads can be started (with none
    /// running at all, the process aborts). `None`: as many as there are
    /// such calls waiting. Default 64. A call back into the library from
    /// such a host thread, and the library's calls into the host it makes
    /// meanwhile, stay on that one host thread however deep, as for a
    /// worker. Libraries whose threads wait on each other through the host
    /// (one thread's call into the host blocks until another thread's is
    /// answered) deadlock once every host thread holds such a call: raise
    /// the bound for them, or choose `None`.
    pub callback_threads: Option<usize>,
    /// How many copies of tables the loader makes and keeps for the life of
    /// the process: a kind's or an object's table that addresses foreign
    /// code is copied with each such slot made callable from host code, once
    /// per address and contents. Past the bound, a table handed over at run
    /// time is refused: an object a library returns or passes, or a table
    /// given to [`Remote::from_raw`](crate::library::Remote::from_raw), as
    /// [`KindMismatch::TableCopies`](crate::library::KindMismatch::TableCopies),
    /// which a kind's slot answers as `GUATIAO_ERR_WRONG_KIND`; a descriptor
    /// read with [`ProviderInfo::view`](crate::library::ProviderInfo::view)
    /// or answered unpinned by a host's services, as no view. The tables of
    /// a library the registry loads are copied whatever the count. Default
    /// 4096.
    pub max_table_copies: usize,
    /// How many bytes either side of a foreign thread's thread pointer the
    /// program looks through for the thread-local mark that tells the
    /// foreign C library's threads from the host's; past it the start is
    /// [`Error::NoMark`]. Default 512, which holds glibc's block on both
    /// architectures; zero and more than 4096 are refused. The search stops
    /// at the mark, found within a few words; only when it is missing does
    /// it read the whole window, and a window wider than the thread's own
    /// descriptor and static thread-local block may then fault at the start.
    pub mark_search: usize,
    /// How long a call waits for a free worker once every one of the
    /// `max_workers` is busy: past it the call is [`Error::Busy`] and runs
    /// nothing. `None` waits for ever. Default 30 s. A job already running is
    /// never interrupted, so this bounds the wait, not the work; and it
    /// bounds the calls this crate makes as `Result`s (`open`, `symbol`,
    /// `close`, [`Foreign::call`](super::Foreign::call)), not a library's
    /// own functions called through their stubs, which have no way to answer
    /// an error and wait for a worker as long as it takes.
    pub worker_wait: Option<Duration>,
    /// How long a worker past the first `workers` waits for a job before
    /// it ends its thread, so a burst of calls does not leave its threads
    /// and their stacks for the life of the process. The next call that
    /// finds every worker busy starts one again. The first `workers` and
    /// the thread `ld.so` starts on stay. `None` keeps every worker.
    /// Default 60 s; zero is refused.
    pub worker_idle: Option<Duration>,
    /// The signals workers block. Default: every asynchronous signal
    /// ([`SignalSet::asynchronous`]), so a signal meant for the host never
    /// runs its handler on a foreign thread. glibc keeps its own two (32 and
    /// 33) open whatever is asked.
    pub blocked_signals: SignalSet,
    /// The environment the foreign C library starts with. Default: the
    /// host's, without the variables glibc ignores in a set-id program
    /// ([`Environment::WithoutLoaderVariables`]).
    pub environment: Environment,
    /// How long to wait for the foreign C library to report ready. `None`
    /// waits for ever. Default 10 s.
    pub start_timeout: Option<Duration>,
    /// How many bytes of a `dlerror` message are kept. Default 1024.
    pub error_capacity: usize,
    /// The most bytes a library's declaration may span. Default 4096, as a
    /// scan reads.
    pub declaration_window: usize,
    /// Read a declaration whose size the library's symbol table does not
    /// give, up to the window. Default false: such a declaration is
    /// refused, since reading a window past its end may leave the image.
    pub read_unsized_declaration: bool,
    /// What [`Foreign::open`](super::Foreign::open) passes to `dlopen`.
    /// Default `NOW | LOCAL`: every symbol bound before the library's code
    /// runs, none made visible to the next library.
    pub open_flags: OpenFlags,
    /// Start even when the host handles signal 32 or 33, which glibc takes
    /// when it starts. Default false.
    pub allow_reserved_signal_handlers: bool,
    /// Fence the program break before the foreign C library starts, so
    /// neither allocator grows it from a stale idea of where it ends.
    /// Default true.
    pub fence_program_break: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            ld_so: None,
            accept_any_ld_so: false,
            needed: DEFAULT_NEEDED.iter().map(|&n| n.into()).collect(),
            workers: 2,
            max_workers: 256,
            bootstrap_stack: 8 << 20,
            stack_alignment: 16,
            worker_stack: None,
            spin: 2000,
            stack_arguments: 256,
            callback_threads: Some(64),
            max_table_copies: 4096,
            mark_search: 512,
            worker_wait: Some(Duration::from_secs(30)),
            worker_idle: Some(Duration::from_secs(60)),
            blocked_signals: SignalSet::asynchronous(),
            environment: Environment::default(),
            start_timeout: Some(Duration::from_secs(10)),
            error_capacity: 1024,
            declaration_window: 4096,
            read_unsized_declaration: false,
            open_flags: OpenFlags::NOW | OpenFlags::LOCAL,
            allow_reserved_signal_handlers: false,
            fence_program_break: true,
        }
    }
}

impl Settings {
    /// Refuses a value that cannot work.
    pub(crate) fn check(&self) -> Result<(), Error> {
        let refuse = |name, reason: &str| {
            Err(Error::Setting {
                name,
                reason: reason.into(),
            })
        };
        if self.workers == 0 {
            return refuse("workers", "every job runs on a worker: at least one");
        }
        if self.max_workers < self.workers {
            return refuse("max_workers", "fewer than the workers started");
        }
        if u32::try_from(self.max_workers).is_err() {
            return refuse("max_workers", "more than the loader counts (u32)");
        }
        if !self.stack_alignment.is_power_of_two() || self.stack_alignment < 16 {
            return refuse(
                "stack_alignment",
                "a power of two of at least 16, as both ABIs require",
            );
        }
        if !self.stack_arguments.is_multiple_of(16) {
            return refuse(
                "stack_arguments",
                "a multiple of 16, so the stack stays aligned",
            );
        }
        if self.callback_threads == Some(0) {
            return refuse(
                "callback_threads",
                "a call from a library's own thread needs a host thread: at least one",
            );
        }
        if self.mark_search == 0 {
            return refuse(
                "mark_search",
                "the program would look nowhere for the mark: at least one byte",
            );
        }
        if self.mark_search > MARK_SEARCH_MAX {
            return refuse(
                "mark_search",
                "at most 4096: further from the thread pointer may not be mapped",
            );
        }
        if self.worker_idle == Some(Duration::ZERO) {
            return refuse(
                "worker_idle",
                "a worker would end before it ran a job: `None` keeps every worker",
            );
        }
        if self.needed.iter().any(|n| n.is_empty() || n.contains('\0')) {
            return refuse("needed", "a library name is empty or holds a NUL byte");
        }
        if self.ld_so.as_ref().is_some_and(|p| !p.is_absolute()) {
            return refuse(
                "ld_so",
                "an absolute path: a relative one would be read against the working directory",
            );
        }
        if let Environment::Exact(entries) = &self.environment
            && entries.iter().any(|e| e.as_bytes().contains(&0))
        {
            return refuse("environment", "an entry holds a NUL byte");
        }
        Ok(())
    }

    /// The first field whose value differs between the two, by name, as
    /// equality compares them.
    pub(crate) fn first_difference(&self, other: &Settings) -> Option<&'static str> {
        if self.interpreter() != other.interpreter() {
            return Some("ld_so");
        }
        // Destructured, so a new field cannot be left out of the comparison.
        let Settings {
            ld_so,
            accept_any_ld_so,
            needed,
            workers,
            max_workers,
            bootstrap_stack,
            stack_alignment,
            worker_stack,
            spin,
            stack_arguments,
            callback_threads,
            max_table_copies,
            mark_search,
            worker_wait,
            worker_idle,
            blocked_signals,
            environment,
            start_timeout,
            error_capacity,
            declaration_window,
            read_unsized_declaration,
            open_flags,
            allow_reserved_signal_handlers,
            fence_program_break,
        } = self;
        macro_rules! first {
            ($($field:ident),* $(,)?) => {
                $(if *$field != other.$field {
                    return Some(stringify!($field));
                })*
            };
        }
        // `ld_so` compared above, by the interpreter it names.
        let _ = ld_so;
        first!(
            accept_any_ld_so,
            needed,
            workers,
            max_workers,
            bootstrap_stack,
            stack_alignment,
            worker_stack,
            spin,
            stack_arguments,
            callback_threads,
            max_table_copies,
            mark_search,
            worker_wait,
            worker_idle,
            blocked_signals,
            environment,
            start_timeout,
            error_capacity,
            declaration_window,
            read_unsized_declaration,
            open_flags,
            allow_reserved_signal_handlers,
            fence_program_break,
        );
        None
    }
}

impl PartialEq for Settings {
    fn eq(&self, other: &Settings) -> bool {
        self.first_difference(other).is_none()
    }
}

impl Eq for Settings {}

impl Settings {
    /// The program `ld.so` would start with these settings, as bytes: what
    /// [`Foreign::start`](super::Foreign::start) maps, here with a
    /// thread-local mark of zeroes.
    pub fn program(&self) -> Vec<u8> {
        helper::write(
            self.interpreter().as_os_str().as_bytes(),
            &self.needed,
            [0, 0],
        )
        .bytes
    }

    /// The C library versions that program needs. The newest of them is
    /// the oldest C library it runs on.
    pub fn program_needs(&self) -> Result<Vec<VersionNeed>, Error> {
        let bytes = self.program();
        Elf::parse(&bytes)
            .and_then(|e| e.version_needs())
            .map_err(|reason| Error::Program { reason })
    }

    /// The dynamic linker these settings enter.
    pub fn interpreter(&self) -> PathBuf {
        self.ld_so
            .clone()
            .unwrap_or_else(|| PathBuf::from(DEFAULT_LD_SO))
    }
}

/// What glibc removes from a set-id program's environment besides `LD_*`
/// (`UNSECURE_ENVVARS` in its `sysdeps/generic/unsecvars.h`, as of 2.43):
/// each names a file it reads or loads, or tunes its allocator.
const UNSECURE: [&[u8]; 20] = [
    b"GCONV_PATH",
    b"GETCONF_DIR",
    b"GLIBC_TUNABLES",
    b"HOSTALIASES",
    b"LOCALDOMAIN",
    b"LOCPATH",
    b"MALLOC_ARENA_MAX",
    b"MALLOC_ARENA_TEST",
    b"MALLOC_MMAP_MAX_",
    b"MALLOC_MMAP_THRESHOLD_",
    b"MALLOC_PERTURB_",
    b"MALLOC_TOP_PAD_",
    b"MALLOC_TRACE",
    b"MALLOC_TRIM_THRESHOLD_",
    b"NIS_PATH",
    b"NLSPATH",
    b"RESOLV_HOST_CONF",
    b"RES_OPTIONS",
    b"TMPDIR",
    b"TZDIR",
];

/// The environment the foreign C library starts with. It reads it once, so
/// a later change to the host's environment does not reach it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Environment {
    /// The host's, without what glibc drops for a set-id program: every
    /// `LD_*` variable and its other unsecure ones (`GLIBC_TUNABLES`,
    /// `GCONV_PATH`, `LOCPATH`, `NLSPATH`, `HOSTALIASES`, `RES_OPTIONS`,
    /// `LOCALDOMAIN`, `RESOLV_HOST_CONF`, `NIS_PATH`, `GETCONF_DIR`, `TZDIR`,
    /// `TMPDIR` and the `MALLOC_*` tunables). Several name a file the
    /// foreign C library reads or a library it maps, which a static host
    /// was never subject to.
    #[default]
    WithoutLoaderVariables,
    /// The host's as it is.
    Inherit,
    /// Exactly these `NAME=value` entries. One holding a NUL byte is
    /// refused when the loader starts.
    Exact(Vec<OsString>),
}

impl Environment {
    /// The entries, each with its NUL, from the host's environment.
    pub(crate) fn entries(&self) -> Vec<Vec<u8>> {
        self.entries_from(std::env::vars_os())
    }

    /// The entries, each with its NUL, from `host` as the host's.
    fn entries_from(&self, host: impl Iterator<Item = (OsString, OsString)>) -> Vec<Vec<u8>> {
        let with_nul = |mut bytes: Vec<u8>| {
            bytes.push(0);
            bytes
        };
        let keep = |name: &[u8]| match self {
            Environment::WithoutLoaderVariables => {
                !name.starts_with(b"LD_") && !UNSECURE.contains(&name)
            }
            _ => true,
        };
        match self {
            Environment::WithoutLoaderVariables | Environment::Inherit => host
                .filter(|(name, _)| keep(name.as_bytes()))
                .map(|(name, value)| {
                    let mut entry = name.as_bytes().to_vec();
                    entry.push(b'=');
                    entry.extend_from_slice(value.as_bytes());
                    with_nul(entry)
                })
                .collect(),
            // `Settings::check` refused an entry holding a NUL.
            Environment::Exact(entries) => entries
                .iter()
                .map(|e| with_nul(e.as_bytes().to_vec()))
                .collect(),
        }
    }
}

/// A set of signals 1 to 64.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SignalSet(u64);

/// Faults the kernel raises on the thread that caused them, which blocking
/// cannot defer: illegal instruction, trap, bus error, floating point,
/// segmentation fault, bad system call.
const SYNCHRONOUS: [u32; 6] = [4, 5, 7, 8, 11, 31];

/// cbindgen:ignore
impl SignalSet {
    /// No signal.
    pub const EMPTY: SignalSet = SignalSet(0);

    /// Every signal.
    pub const fn all() -> SignalSet {
        SignalSet(u64::MAX)
    }

    /// Every signal but the synchronous faults.
    pub const fn asynchronous() -> SignalSet {
        let mut set = SignalSet::all();
        let mut i = 0;
        while i < SYNCHRONOUS.len() {
            set = set.without(SYNCHRONOUS[i]);
            i += 1;
        }
        set
    }

    /// The set from its bits: signal `n` is bit `n - 1`.
    pub const fn from_bits(bits: u64) -> SignalSet {
        SignalSet(bits)
    }

    /// Signal `n` is bit `n - 1`.
    pub const fn bits(self) -> u64 {
        self.0
    }

    /// With `signal` (1 to 64; another number changes nothing).
    pub const fn with(self, signal: u32) -> SignalSet {
        match bit(signal) {
            Some(b) => SignalSet(self.0 | b),
            None => self,
        }
    }

    /// Without `signal`.
    pub const fn without(self, signal: u32) -> SignalSet {
        match bit(signal) {
            Some(b) => SignalSet(self.0 & !b),
            None => self,
        }
    }

    /// Whether `signal` is in the set.
    pub const fn contains(self, signal: u32) -> bool {
        match bit(signal) {
            Some(b) => self.0 & b != 0,
            None => false,
        }
    }

    /// Whether the set is empty.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The signals in the set, lowest first.
    pub fn iter(self) -> impl Iterator<Item = u32> {
        (1..=64).filter(move |&s| self.contains(s))
    }
}

const fn bit(signal: u32) -> Option<u64> {
    if matches!(signal, 1..=64) {
        Some(1 << (signal - 1))
    } else {
        None
    }
}

/// `dlopen`'s flags, as glibc numbers them on x86_64 and aarch64.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpenFlags(i32);

/// cbindgen:ignore
impl OpenFlags {
    /// Bind each function on its first call.
    pub const LAZY: OpenFlags = OpenFlags(0x1);
    /// Bind every symbol before `dlopen` returns.
    pub const NOW: OpenFlags = OpenFlags(0x2);
    /// Only answer a library already open.
    pub const NOLOAD: OpenFlags = OpenFlags(0x4);
    /// Prefer the library's own symbols to the global scope's.
    pub const DEEPBIND: OpenFlags = OpenFlags(0x8);
    /// Make the library's symbols visible to libraries opened later.
    pub const GLOBAL: OpenFlags = OpenFlags(0x100);
    /// Keep them to the library (the default when `GLOBAL` is absent).
    pub const LOCAL: OpenFlags = OpenFlags(0);
    /// Never unmap the library, even after `dlclose`.
    pub const NODELETE: OpenFlags = OpenFlags(0x1000);

    /// The flags from `dlopen`'s integer.
    pub const fn from_bits(bits: i32) -> OpenFlags {
        OpenFlags(bits)
    }

    /// `dlopen`'s integer.
    pub const fn bits(self) -> i32 {
        self.0
    }
}

impl BitOr for OpenFlags {
    type Output = OpenFlags;
    fn bitor(self, other: OpenFlags) -> OpenFlags {
        OpenFlags(self.0 | other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_that_cannot_work_are_refused_and_the_rest_taken() {
        let mut s = Settings::default();
        assert!(s.check().is_ok());
        s.workers = 0;
        assert!(matches!(
            s.check(),
            Err(Error::Setting {
                name: "workers",
                ..
            })
        ));
        s.workers = 2;
        for bad in [0, 8, 24] {
            s.stack_alignment = bad;
            assert!(matches!(
                s.check(),
                Err(Error::Setting {
                    name: "stack_alignment",
                    ..
                })
            ));
        }
        s.stack_alignment = 64;
        s.stack_arguments = 24;
        assert!(s.check().is_err());
        s.stack_arguments = 0;
        s.max_workers = 1;
        assert!(s.check().is_err());
        s.max_workers = 2;
        s.mark_search = 0;
        assert!(matches!(
            s.check(),
            Err(Error::Setting {
                name: "mark_search",
                ..
            })
        ));
        s.mark_search = 8;
        s.callback_threads = None;
        s.max_table_copies = 0;
        s.spin = 0;
        s.error_capacity = 0;
        s.declaration_window = 0;
        assert!(s.check().is_ok());
    }

    #[test]
    fn an_exact_entry_holding_a_nul_is_refused_naming_the_environment() {
        let mut s = Settings {
            environment: Environment::Exact(vec!["A=b".into()]),
            ..Settings::default()
        };
        assert!(s.check().is_ok());
        s.environment = Environment::Exact(vec!["A=b".into(), "A=\0b".into()]);
        assert!(matches!(
            s.check(),
            Err(Error::Setting {
                name: "environment",
                ..
            })
        ));
    }

    #[test]
    fn a_relative_ld_so_is_refused() {
        let mut s = Settings {
            ld_so: Some("/lib/ld.so".into()),
            ..Settings::default()
        };
        assert!(s.check().is_ok());
        for relative in ["ld.so", "lib/ld.so", "./ld.so"] {
            s.ld_so = Some(relative.into());
            assert!(
                matches!(s.check(), Err(Error::Setting { name: "ld_so", .. })),
                "{relative}"
            );
        }
    }

    #[test]
    fn the_default_environment_drops_what_glibc_drops_for_a_set_id_program() {
        let host = [
            ("PATH", "/bin"),
            ("HOME", "/home/a"),
            ("GCONV_PATH", "/tmp/gconv"),
            ("LOCPATH", "/tmp/locale"),
            ("NLSPATH", "/tmp/nls"),
            ("LD_PRELOAD", "/tmp/x.so"),
            ("LD_LIBRARY_PATH", "/tmp"),
            ("GLIBC_TUNABLES", "glibc.malloc.arena_max=1"),
            ("MALLOC_TRACE", "/tmp/trace"),
            ("TZDIR", "/tmp/zones"),
            ("RES_OPTIONS", "debug"),
            ("HOSTALIASES", "/tmp/aliases"),
            ("GCONV_PATH_NOT", "kept"),
        ];
        let vars = || {
            host.iter()
                .map(|&(n, v)| (OsString::from(n), OsString::from(v)))
        };
        let kept = Environment::WithoutLoaderVariables.entries_from(vars());
        let names: Vec<&[u8]> = kept
            .iter()
            .map(|e| &e[..e.iter().position(|&b| b == b'=').unwrap()])
            .collect();
        assert_eq!(
            names,
            [b"PATH".as_slice(), b"HOME", b"GCONV_PATH_NOT"],
            "{kept:?}"
        );
        assert_eq!(kept[0], b"PATH=/bin\0");
        assert_eq!(Environment::Inherit.entries_from(vars()).len(), host.len());
    }

    #[test]
    fn the_first_difference_is_named() {
        let s = Settings::default();
        assert_eq!(s.first_difference(&Settings::default()), None);
        assert_eq!(s, Settings::default());
        let other = Settings {
            workers: 5,
            spin: 1,
            ..Settings::default()
        };
        assert_eq!(s.first_difference(&other), Some("workers"));
        assert_ne!(s, other);
        let other = Settings {
            fence_program_break: false,
            ..Settings::default()
        };
        assert_eq!(s.first_difference(&other), Some("fence_program_break"));
    }

    #[test]
    fn ld_so_compares_by_the_interpreter_it_names() {
        let named = Settings {
            ld_so: Some(DEFAULT_LD_SO.into()),
            ..Settings::default()
        };
        assert_eq!(named, Settings::default());
        assert_eq!(named.first_difference(&Settings::default()), None);
        let other = Settings {
            ld_so: Some("/opt/glibc/lib/ld-linux.so".into()),
            ..Settings::default()
        };
        assert_eq!(other.first_difference(&named), Some("ld_so"));
    }

    #[test]
    fn a_mark_search_wider_than_a_page_is_refused() {
        let wide = |mark_search| Settings {
            mark_search,
            ..Settings::default()
        };
        assert!(wide(4096).check().is_ok());
        assert!(matches!(
            wide(4097).check(),
            Err(Error::Setting {
                name: "mark_search",
                ..
            })
        ));
        assert!(wide(usize::MAX).check().is_err());
    }

    #[test]
    fn the_default_blocked_set_leaves_only_the_faults_open() {
        let set = SignalSet::asynchronous();
        for s in SYNCHRONOUS {
            assert!(!set.contains(s));
        }
        assert!(set.contains(2) && set.contains(15) && set.contains(64));
        assert_eq!(set.iter().count(), 64 - SYNCHRONOUS.len());
        assert!(!SignalSet::EMPTY.with(0).with(65).contains(65));
    }
}
