// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! libjulia, opened at run time, and the thread Julia runs on.
//!
//! The thread that runs `jl_init` is Julia's first, and is left in Julia's
//! GC-unsafe state: a collection another thread starts waits for it to
//! reach a safepoint, which a thread blocked outside Julia never does. So
//! Julia gets a thread of its own, which parks in a GC-safe region between
//! requests and leaves it only to run one. A provider's slots are Julia
//! functions the host calls directly from any thread, which Julia adopts.

use alloc::ffi::CString;
use core::ffi::{CStr, c_char, c_int, c_void};
use std::sync::mpsc::{Receiver, Sender};

/// What `serve.jl` defines, evaluated once when Julia starts.
const SERVE: &str = include_str!("serve.jl");

type Value = *mut c_void;

/// The functions of libjulia this file calls, as its headers give them
/// (`julia.h`, the same from 1.10 to 1.13).
#[derive(Clone, Copy)]
struct Api {
    init: unsafe extern "C" fn(),
    eval_string: unsafe extern "C" fn(*const c_char) -> Value,
    exception_occurred: unsafe extern "C" fn() -> Value,
    typeof_str: unsafe extern "C" fn(Value) -> *const c_char,
    call1: unsafe extern "C" fn(Value, Value) -> Value,
    pchar_to_string: unsafe extern "C" fn(*const c_char, usize) -> Value,
    string_ptr: unsafe extern "C" fn(Value) -> *const c_char,
    /// Exported by libjulia-internal, as the binding's `ccall(:jl_gc_safe_enter, Int8, ())`
    /// reaches it: the state left, to hand back to `safe_leave`.
    safe_enter: unsafe extern "C" fn() -> i8,
    safe_leave: unsafe extern "C" fn(i8),
}

/// A request run on Julia's thread, outside the GC-safe region.
pub(crate) type Job = Box<dyn FnOnce(&Julia) + Send>;

/// Julia, as its own thread sees it: what a [`Job`] calls.
pub(crate) struct Julia {
    api: Api,
    open: Value,
    close: Value,
}

impl Julia {
    /// `serve.jl`'s `open_library(request)`.
    pub(crate) fn open(&self, fields: &[&str]) -> Result<String, String> {
        self.call(self.open, fields)
    }

    /// `serve.jl`'s `close_library(request)`.
    pub(crate) fn close(&self, id: &str) -> Result<String, String> {
        self.call(self.close, &[id])
    }

    fn call(&self, function: Value, fields: &[&str]) -> Result<String, String> {
        call(&self.api, function, fields)
    }
}

/// Runs `function` of `serve.jl` with `fields` joined by NUL, and reads its
/// answer. Only on Julia's thread, outside the GC-safe region.
fn call(api: &Api, function: Value, fields: &[&str]) -> Result<String, String> {
    let request = fields.join("\0");
    // SAFETY: Julia is started and this is its thread, in the unsafe
    // state. The string is made and handed to `jl_call1` with nothing
    // allocating between, so no collection can free it unrooted; the
    // function is a global of `serve.jl`'s module, rooted there.
    let answer = unsafe {
        let text = (api.pchar_to_string)(request.as_ptr().cast(), request.len());
        (api.call1)(function, text)
    };
    if answer.is_null() {
        return Err(exception(api));
    }
    // SAFETY: `serve.jl` answers a `String`, NUL-terminated by Julia; it
    // is copied out before anything else runs in Julia.
    let text = unsafe { CStr::from_ptr((api.string_ptr)(answer)) }
        .to_string_lossy()
        .into_owned();
    match text.split_once('\n') {
        Some(("ok", rest)) => Ok(rest.to_string()),
        Some(("error", rest)) => Err(rest.to_string()),
        _ => Err(format!(
            "Julia answered what the source cannot read: {text}"
        )),
    }
}

/// The type of the exception Julia holds, in words.
fn exception(api: &Api) -> String {
    // SAFETY: on Julia's thread; the exception is only named.
    let raised = unsafe { (api.exception_occurred)() };
    if raised.is_null() {
        return "Julia answered nothing".to_string();
    }
    // SAFETY: a live Julia value; its type's name is a static string.
    let name = unsafe { CStr::from_ptr((api.typeof_str)(raised)) };
    format!("Julia raised {}", name.to_string_lossy())
}

/// What Julia is started with.
pub(crate) struct Boot {
    pub(crate) library: std::path::PathBuf,
    pub(crate) bindir: std::path::PathBuf,
    /// `serve.jl`'s `boot` request: project, guatiao library, load path.
    pub(crate) fields: Vec<String>,
}

/// Starts Julia on a thread of its own and answers once it serves
/// requests, or why it did not start. Julia never stops.
pub(crate) fn start(boot: Boot) -> Result<Sender<Job>, String> {
    let (jobs, queue) = std::sync::mpsc::channel::<Job>();
    let (ready, started) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("julia".to_string())
        // Julia's first task runs on this thread's stack, which compiling
        // a package goes deep into.
        .stack_size(16 << 20)
        .spawn(move || run(&boot, &ready, &queue))
        .map_err(|e| format!("no thread for Julia: {e}"))?;
    started
        .recv()
        .map_err(|_| "Julia's thread ended as it started".to_string())??;
    Ok(jobs)
}

fn run(boot: &Boot, ready: &Sender<Result<(), String>>, queue: &Receiver<Job>) {
    let julia = match booted(boot) {
        Ok(julia) => julia,
        Err(why) => {
            let _ = ready.send(Err(why));
            return;
        }
    };
    let api = julia.api;
    // SAFETY: Julia's thread, started and in the unsafe state.
    let mut state = unsafe { (api.safe_enter)() };
    let _ = ready.send(Ok(()));
    while let Ok(job) = queue.recv() {
        // SAFETY: back into the state the region was entered from.
        unsafe { (api.safe_leave)(state) };
        let ran = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| job(&julia)));
        if let Err(payload) = ran {
            core::mem::forget(payload);
        }
        // SAFETY: as above, parked until the next request.
        state = unsafe { (api.safe_enter)() };
    }
}

/// Opens libjulia, starts Julia and has it serve.
fn booted(boot: &Boot) -> Result<Julia, String> {
    os::prepare(&boot.bindir);
    let handle = os::open(&boot.library)?;
    let api = api(handle)?;
    // SAFETY: libjulia is loaded and not started (`runtime` refuses a
    // process where Julia runs); this thread becomes Julia's first.
    unsafe { (api.init)() };
    match served(boot, api) {
        Ok(julia) => Ok(julia),
        Err(why) => {
            // SAFETY: Julia's thread, in the unsafe state. Nothing runs in
            // Julia here again, and Julia's other threads wait for no one.
            unsafe { (api.safe_enter)() };
            Err(why)
        }
    }
}

/// Evaluates `serve.jl` in the Julia just started and runs its `boot`.
fn served(boot: &Boot, api: Api) -> Result<Julia, String> {
    let module = CString::new(SERVE).map_err(|_| "serve.jl holds a NUL".to_string())?;
    // SAFETY: Julia is started on this thread; the text is NUL-terminated.
    let defined = unsafe { (api.eval_string)(module.as_ptr()) };
    if defined.is_null() {
        return Err(format!(
            "Julia did not read the source's own code: {}",
            exception(&api)
        ));
    }
    let function = |name: &CStr| -> Result<Value, String> {
        // SAFETY: as above; the answer is a global of the module just
        // defined, rooted there.
        let found = unsafe { (api.eval_string)(name.as_ptr()) };
        if found.is_null() {
            Err(format!("Julia has no {}", name.to_string_lossy()))
        } else {
            Ok(found)
        }
    };
    let boot_function = function(c"Main.__GuatiaoSourceJulia.boot")?;
    let julia = Julia {
        api,
        open: function(c"Main.__GuatiaoSourceJulia.open_library")?,
        close: function(c"Main.__GuatiaoSourceJulia.close_library")?,
    };
    let fields: Vec<&str> = boot.fields.iter().map(String::as_str).collect();
    call(&api, boot_function, &fields)?;
    Ok(julia)
}

macro_rules! function {
    ($handle:expr, $name:literal) => {{
        let found = os::symbol($handle, $name);
        if found.is_null() {
            return Err(format!(
                "libjulia has no `{}`: it is not a Julia this source runs (1.10 or later)",
                $name.to_string_lossy()
            ));
        }
        // SAFETY: the function of that name in libjulia, whose signature
        // is the field's (`julia.h`); a function pointer is one word.
        unsafe { function_at(found) }
    }};
}

/// The function at `found`, as the type `F` its use names.
///
/// # Safety
///
/// `found` is a function whose signature is `F`'s, a function pointer type.
unsafe fn function_at<F: Copy>(found: *mut c_void) -> F {
    const { assert!(size_of::<F>() == size_of::<*mut c_void>()) };
    // SAFETY: the caller's word: `F` is a function pointer, one word, to
    // the function at `found`.
    unsafe { core::mem::transmute_copy::<*mut c_void, F>(&found) }
}

fn api(handle: *mut c_void) -> Result<Api, String> {
    Ok(Api {
        init: function!(handle, c"jl_init"),
        eval_string: function!(handle, c"jl_eval_string"),
        exception_occurred: function!(handle, c"jl_exception_occurred"),
        typeof_str: function!(handle, c"jl_typeof_str"),
        call1: function!(handle, c"jl_call1"),
        pchar_to_string: function!(handle, c"jl_pchar_to_string"),
        string_ptr: function!(handle, c"jl_string_ptr"),
        safe_enter: function!(handle, c"jl_gc_safe_enter"),
        safe_leave: function!(handle, c"jl_gc_safe_leave"),
    })
}

/// Whether a Julia this file did not start runs in the process: the host
/// is Julia, or another copy of this file started one.
pub(crate) fn running_elsewhere() -> bool {
    let found = os::loaded_symbol(c"jl_is_initialized");
    if found.is_null() {
        return false;
    }
    // SAFETY: libjulia's `int jl_is_initialized(void)`, callable from any
    // thread, before and after `jl_init`.
    let initialized: unsafe extern "C" fn() -> c_int = unsafe { core::mem::transmute(found) };
    // SAFETY: as above.
    unsafe { initialized() != 0 }
}

/// This file's own path, so the Julia binding calls the guatiao functions
/// it exports.
pub(crate) fn own_path() -> Option<String> {
    os::own_path((own_path as fn() -> Option<String>) as *const c_void)
}

#[cfg(windows)]
mod os {
    use core::ffi::{CStr, c_char, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x8;
    const FROM_ADDRESS: u32 = 0x4;
    const UNCHANGED_REFCOUNT: u32 = 0x2;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetModuleHandleExW(flags: u32, address: *const c_void, module: *mut *mut c_void) -> i32;
        fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
    }

    fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
        text.encode_wide().chain(Some(0)).collect()
    }

    /// Julia's `bin` first on `PATH`: Julia loads the libraries it ships
    /// (`libpcre2-8`, `libgmp`) by bare name, from there.
    pub(super) fn prepare(bindir: &Path) {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs: Vec<std::path::PathBuf> = std::env::split_paths(&path).collect();
        if dirs.first().map(std::path::PathBuf::as_path) == Some(bindir) {
            return;
        }
        dirs.insert(0, bindir.to_path_buf());
        if let Ok(joined) = std::env::join_paths(dirs) {
            // SAFETY: Windows keeps the environment behind a lock of its
            // own, so a read on another thread sees the old value or the new.
            unsafe { std::env::set_var("PATH", joined) };
        }
    }

    /// libjulia, its sibling DLLs found beside it.
    pub(super) fn open(path: &Path) -> Result<*mut c_void, String> {
        let name = wide(path.as_os_str());
        // SAFETY: a NUL-terminated wide path; the module stays loaded for
        // the process.
        let handle = unsafe {
            LoadLibraryExW(
                name.as_ptr(),
                core::ptr::null_mut(),
                LOAD_WITH_ALTERED_SEARCH_PATH,
            )
        };
        if handle.is_null() {
            return Err(format!(
                "{} did not load: {}",
                path.display(),
                std::io::Error::last_os_error()
            ));
        }
        Ok(handle)
    }

    /// `name` in `module`, else in libjulia-internal, where
    /// `jl_gc_safe_enter` is.
    pub(super) fn symbol(module: *mut c_void, name: &CStr) -> *mut c_void {
        // SAFETY: a loaded module and a NUL-terminated name.
        let found = unsafe { GetProcAddress(module, name.as_ptr()) };
        if !found.is_null() {
            return found;
        }
        let internal = wide(std::ffi::OsStr::new("libjulia-internal.dll"));
        // SAFETY: a NUL-terminated name; no reference is taken.
        let internal = unsafe { GetModuleHandleW(internal.as_ptr()) };
        if internal.is_null() {
            return internal;
        }
        // SAFETY: as above.
        unsafe { GetProcAddress(internal, name.as_ptr()) }
    }

    /// `name` in the libjulia the process has loaded, or null.
    pub(super) fn loaded_symbol(name: &CStr) -> *mut c_void {
        let library = wide(std::ffi::OsStr::new("libjulia.dll"));
        // SAFETY: a NUL-terminated name; no reference is taken.
        let module = unsafe { GetModuleHandleW(library.as_ptr()) };
        if module.is_null() {
            return module;
        }
        symbol(module, name)
    }

    pub(super) fn own_path(address: *const c_void) -> Option<String> {
        let mut module = core::ptr::null_mut();
        // SAFETY: an address inside this module, and a writable handle slot;
        // the reference count is left as it is.
        if unsafe { GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, address, &mut module) }
            == 0
        {
            return None;
        }
        let mut name = vec![0u16; 32 * 1024];
        // SAFETY: the module just found, and a buffer of the length given.
        let len =
            unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
        (len > 0 && len < name.len()).then(|| String::from_utf16_lossy(&name[..len]))
    }
}

#[cfg(unix)]
mod os {
    use core::ffi::{CStr, c_char, c_int, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    /// Julia finds what it ships through its own paths.
    pub(super) fn prepare(_: &Path) {}

    fn error() -> String {
        // SAFETY: the loader's last message, NUL-terminated, or null.
        let message = unsafe { libc::dlerror() };
        if message.is_null() {
            "the loader gave no reason".to_string()
        } else {
            // SAFETY: as above.
            unsafe { CStr::from_ptr(message) }
                .to_string_lossy()
                .into_owned()
        }
    }

    /// libjulia, its symbols global: libjulia-internal resolves against them.
    pub(super) fn open(path: &Path) -> Result<*mut c_void, String> {
        let name = alloc::ffi::CString::new(path.as_os_str().as_bytes())
            .map_err(|_| format!("{} holds a NUL", path.display()))?;
        // SAFETY: a NUL-terminated path; the handle stays open for the process.
        let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
        if handle.is_null() {
            return Err(format!("{} did not load: {}", path.display(), error()));
        }
        Ok(handle)
    }

    /// `name` in `handle`, else anywhere in the process, as
    /// `jl_gc_safe_enter` is in libjulia-internal.
    pub(super) fn symbol(handle: *mut c_void, name: &CStr) -> *mut c_void {
        // SAFETY: a handle `dlopen` answered and a NUL-terminated name.
        let found = unsafe { libc::dlsym(handle, name.as_ptr()) };
        if !found.is_null() {
            return found;
        }
        // SAFETY: the global scope and a NUL-terminated name.
        unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) }
    }

    /// `name` in the libjulia the process has loaded, or null. By symbol: a
    /// Julia program links libjulia and this file opens it globally, and
    /// its file name carries Julia's version.
    pub(super) fn loaded_symbol(name: &CStr) -> *mut c_void {
        // SAFETY: the global scope and a NUL-terminated name.
        unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) }
    }

    #[repr(C)]
    struct DlInfo {
        fname: *const c_char,
        fbase: *mut c_void,
        sname: *const c_char,
        saddr: *mut c_void,
    }

    unsafe extern "C" {
        fn dladdr(address: *const c_void, info: *mut DlInfo) -> c_int;
    }

    pub(super) fn own_path(address: *const c_void) -> Option<String> {
        let mut info = DlInfo {
            fname: core::ptr::null(),
            fbase: core::ptr::null_mut(),
            sname: core::ptr::null(),
            saddr: core::ptr::null_mut(),
        };
        // SAFETY: an address inside this object, and a writable record.
        if unsafe { dladdr(address, &mut info) } == 0 || info.fname.is_null() {
            return None;
        }
        // SAFETY: the loader's own NUL-terminated name for the object.
        let name = unsafe { CStr::from_ptr(info.fname) };
        let path = std::path::PathBuf::from(name.to_string_lossy().into_owned());
        Some(path.canonicalize().unwrap_or(path).display().to_string())
    }
}

#[cfg(not(any(windows, unix)))]
mod os {
    use core::ffi::{CStr, c_void};
    use std::path::Path;

    pub(super) fn prepare(_: &Path) {}

    pub(super) fn open(path: &Path) -> Result<*mut c_void, String> {
        Err(format!(
            "{}: this platform loads no libraries",
            path.display()
        ))
    }

    pub(super) fn symbol(_: *mut c_void, _: &CStr) -> *mut c_void {
        core::ptr::null_mut()
    }

    pub(super) fn loaded_symbol(_: &CStr) -> *mut c_void {
        core::ptr::null_mut()
    }

    pub(super) fn own_path(_: *const c_void) -> Option<String> {
        None
    }
}
