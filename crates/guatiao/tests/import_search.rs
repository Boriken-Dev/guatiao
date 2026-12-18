// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Where the loader looks for what a library file imports.
//!
//! `tests/c_consumer/import_plugin.c` imports `import_dep.c`. Each case
//! places the files, starts a copy of this binary in a host directory of
//! its own with the current directory and `PATH` the case chooses, and has
//! it load the plugin as a library and add it as a source file under one
//! [`ImportSearch`]. What the child prints says whether the file mapped. A
//! process per case, because a library a process loaded answers every
//! later import of its name, and `PATH` and the current directory belong
//! to the whole process.
//!
//! Its own `main` (`harness = false`): `child <library|path>
//! <load|source|unload> <file> [preload=<file>] [dir=<dir>] [added=<dir>]
//! [released=<name>] [verify=held|copy:<dir>] [refuse=<name>]
//! [allow=unheld] [writer=<file>]` is the child, `dir` a source file's
//! `import_dirs`, `added` a directory the host adds with `AddDllDirectory`,
//! `released` a library `unload` must have let go; `verify` sets a
//! verified load whose check refuses the file named `refuse` and lets the
//! writer it opened on `writer` go when it is shown that file. Anything
//! else runs every case.
//!
//! The fixtures append their names to the file `GUATIAO_IMPORT_MARKER`
//! names when their initialisers run; a child with `verify` prints what
//! ran (`marks=`) and what its check was shown (`checked=`) before its
//! answer.

extern crate alloc;

use alloc::sync::Arc;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

#[path = "support/c_compiler.rs"]
mod c_compiler;

use guatiao::library::{
    Allowance, ImportSearch, LoadError, Loading, Placement, Registry, Skipped, SourceError, Verify,
};
use guatiao::{List, Map};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("child") {
        child(&args[2..]);
        return;
    }
    // The platforms whose loader rules these cases state.
    if !cfg!(any(
        windows,
        target_os = "linux",
        target_os = "freebsd",
        target_os = "macos"
    )) {
        println!("skipped: the import search cases cover Windows, Linux, FreeBSD and macOS");
        return;
    }
    let mut failures = config_cases();
    let Some(cc) = c_compiler::find() else {
        println!("skipped: no C compiler found (as c_library.rs)");
        return;
    };
    let fixtures = Fixtures::build(&cc);
    failures.extend(if cfg!(windows) {
        windows_cases(&fixtures)
    } else {
        unix_cases(&fixtures)
    });
    if failures.is_empty() {
        // Each case copied this binary: the copies go once nothing failed.
        let _ = std::fs::remove_dir_all(&fixtures.root);
        println!("import_search: every case passed");
    } else {
        for failure in &failures {
            eprintln!("FAILED: {failure}");
        }
        std::process::exit(1);
    }
}

/// `import_dirs` that is not a list of text is refused before the file is
/// opened, and is not the source's to see.
fn config_cases() -> Vec<String> {
    let mut failures = Vec::new();
    let mut registry = Registry::new("import_search", "1.0");
    for (value, says) in [
        (guatiao::Value::from("dir"), "is not a list of directories"),
        (
            guatiao::Value::from({
                let mut list = List::new();
                list.push(3_i64);
                list
            }),
            "holds something that is not text",
        ),
    ] {
        let mut config = Map::new();
        config.set("import_dirs", value);
        match registry.add_source_file(Path::new("no-such-source"), &config) {
            Err(e @ SourceError::Config { .. })
                if e.to_string().contains(says)
                    && e.status() == guatiao::Status::GUATIAO_ERR_BAD_VALUE => {}
            other => failures.push(format!("import_dirs refused saying {says:?}: {other:?}")),
        }
    }
    failures
}

/// The child: one load or one source, under one search, printed as
/// `mapped` or `refused: <reason>`.
fn child(args: &[String]) {
    let search = match args[0].as_str() {
        "library" => ImportSearch::Library,
        "path" => ImportSearch::Path,
        other => panic!("no search {other}"),
    };
    let file = Path::new(&args[2]);
    let mut config = Map::new();
    let mut released = None;
    let mut placement = None;
    let mut refuse = None;
    let mut unheld = false;
    let writer: Arc<Mutex<Option<(String, std::fs::File)>>> = Arc::default();
    for extra in &args[3..] {
        if let Some(how) = extra.strip_prefix("verify=") {
            placement = Some(match how.strip_prefix("copy:") {
                Some(dir) => Placement::Copy(PathBuf::from(dir)),
                None if how == "held" => Placement::Held,
                None => panic!("no placement {how}"),
            });
        } else if let Some(name) = extra.strip_prefix("refuse=") {
            refuse = Some(name.to_string());
        } else if extra == "allow=unheld" {
            unheld = true;
        } else if let Some(path) = extra.strip_prefix("writer=") {
            let opened = std::fs::OpenOptions::new()
                .append(true)
                .open(path)
                .expect("the writer opens");
            let name = Path::new(path).file_name().unwrap().to_string_lossy();
            *writer.lock().unwrap() = Some((name.into_owned(), opened));
        } else if let Some(preload) = extra.strip_prefix("preload=") {
            // SAFETY: the test's own fixture, whose initialisers do nothing.
            let library = unsafe { libloading::Library::new(preload) }.expect("the preload maps");
            core::mem::forget(library);
        } else if let Some(dir) = extra.strip_prefix("dir=") {
            let mut dirs = List::new();
            dirs.push(dir);
            config.set("import_dirs", dirs);
        } else if let Some(dir) = extra.strip_prefix("added=") {
            add_dll_directory(Path::new(dir));
        } else if let Some(name) = extra.strip_prefix("released=") {
            released = Some(name.to_string());
        } else {
            panic!("no argument {extra}");
        }
    }
    let mut registry = Registry::new("import_search", "1.0");
    registry.set_import_search(search);
    assert_eq!(registry.import_search(), search);
    let checked: Arc<Mutex<Vec<String>>> = Arc::default();
    if let Some(placement) = placement {
        let (seen, writer) = (Arc::clone(&checked), Arc::clone(&writer));
        let mut verify = Verify::new(placement, move |c| {
            let name = c.path.file_name().unwrap().to_string_lossy().into_owned();
            let dir = c.path.parent().and_then(Path::file_name).unwrap();
            let role = format!("{:?}", c.role).to_lowercase();
            seen.lock()
                .unwrap()
                .push(format!("{role}:{}/{name}", dir.to_string_lossy()));
            let mut writing = writer.lock().unwrap();
            if writing.as_ref().is_some_and(|(n, _)| *n == name) {
                *writing = None;
            }
            match &refuse {
                Some(refused) if *refused == name => Err(format!("{name} is not pinned")),
                _ => Ok(()),
            }
        });
        if unheld {
            verify = verify.allow(Allowance::Unheld);
        }
        registry.set_verify(Some(verify)).expect("offered here");
    }
    let verifying = registry.verifies();
    let answer = match args[1].as_str() {
        "load" => match registry.load_file(file) {
            Ok(Loading::Skipped(Skipped::DeclinedThisHost)) => "mapped".to_string(),
            Ok(Loading::Loaded(loaded)) if verifying => {
                let allowances = loaded
                    .verified()
                    .map(|v| v.allowances.iter().map(ToString::to_string).collect())
                    .unwrap_or_else(Vec::<String>::new);
                println!("allowances={}", allowances.join(","));
                "mapped".to_string()
            }
            Err(LoadError::Open { reason, .. }) => format!("refused: {}", one_line(&reason)),
            Err(e @ (LoadError::Refused { .. } | LoadError::Unverifiable { .. })) => {
                format!("refused: {}", one_line(&e.to_string()))
            }
            other => format!("unexpected: {other:?}"),
        },
        "source" => match registry.add_source_file(file, &config) {
            Err(SourceError::Refused { .. }) => "mapped".to_string(),
            Err(SourceError::Open { reason, .. }) => format!("refused: {}", one_line(&reason)),
            Err(e @ (SourceError::CheckRefused { .. } | SourceError::Unverifiable { .. })) => {
                format!("refused: {}", one_line(&e.to_string()))
            }
            other => format!("unexpected: {other:?}"),
        },
        "unload" => match registry
            .load_file(file)
            .map(|l| l.loaded().map(|l| l.key.to_string()))
        {
            Ok(Some(key)) => match registry.unload(&key) {
                Ok(()) => match released {
                    Some(name) if still_loaded(&name) => {
                        format!("refused: {name} is still mapped after the unload")
                    }
                    _ => "mapped".to_string(),
                },
                Err(e) => format!("unexpected: {e}"),
            },
            Err(LoadError::Open { reason, .. }) => format!("refused: {}", one_line(&reason)),
            other => format!("unexpected: {other:?}"),
        },
        other => panic!("no action {other}"),
    };
    if verifying {
        let marks = std::env::var_os("GUATIAO_IMPORT_MARKER")
            .and_then(|f| std::fs::read_to_string(f).ok())
            .unwrap_or_default();
        println!("marks={}", marks.lines().collect::<Vec<_>>().join(","));
        println!("checked={}", checked.lock().unwrap().join(","));
    }
    println!("{answer}");
}

/// Adds `dir` to the process's DLL search, as a host may.
#[cfg(windows)]
fn add_dll_directory(dir: &Path) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AddDllDirectory(dir: *const u16) -> *mut core::ffi::c_void;
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: a NUL-terminated absolute path.
    let cookie = unsafe { AddDllDirectory(wide.as_ptr()) };
    assert!(
        !cookie.is_null(),
        "AddDllDirectory refused {}",
        dir.display()
    );
}

#[cfg(not(windows))]
fn add_dll_directory(_: &Path) {
    panic!("AddDllDirectory is Windows'");
}

/// Whether a library of this name is still loaded in this process.
#[cfg(windows)]
fn still_loaded(name: &str) -> bool {
    libloading::os::windows::Library::open_already_loaded(name).is_ok()
}

#[cfg(not(windows))]
fn still_loaded(_: &str) -> bool {
    false
}

/// A reason on one line: dyld's run over several, and the parent reads
/// the child's last.
fn one_line(reason: &str) -> String {
    reason.lines().map(str::trim).collect::<Vec<_>>().join(" ")
}

fn dll(stem: &str) -> String {
    format!(
        "{}{stem}{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    )
}

/// The built files, in a directory no case loads from.
struct Fixtures {
    root: PathBuf,
    dep: PathBuf,
    plugin: PathBuf,
    /// Windows: the dependency again, its initialiser refusing.
    refusing_dep: Option<PathBuf>,
    /// Windows: a second dependency, and a plugin importing both.
    second_dep: Option<PathBuf>,
    plugin_two: Option<PathBuf>,
    /// Windows: the plugin as a library that loads and may be unloaded.
    plugin_unloads: Option<PathBuf>,
    /// Windows, with the MSVC delay-load library: the plugin importing
    /// `import_dep` as a delay-load, and the same adding its own directory
    /// to the process's search before the first call.
    plugin_delay: Option<(PathBuf, PathBuf)>,
    /// Windows, where the linker writes forwarders: a library forwarding
    /// the dependency's export, and a plugin importing it from there.
    forwarding: Option<(PathBuf, PathBuf)>,
    /// Windows: `import_dep` again, importing `import_dep2` itself.
    chain_dep: Option<PathBuf>,
    /// Windows: a file named for a system library the plugin imports.
    fake_system: Option<PathBuf>,
    /// Unix: the plugin whose run path is its own directory (`$ORIGIN`,
    /// `@loader_path` on macOS).
    origin_plugin: Option<PathBuf>,
    /// Unix: `import_dep` importing `import_dep2` from its own directory
    /// (`$ORIGIN`), and `import_dep2`.
    origin_chain: Option<(PathBuf, PathBuf)>,
    /// macOS: the plugins and dependencies with the install names and run
    /// paths the Mach-O cases need.
    macho: Option<Macho>,
}

/// The Mach-O fixtures beyond `@rpath/...` with a run path of
/// `@loader_path`.
struct Macho {
    /// A plugin importing `@loader_path/libimport_dep.dylib`, and that
    /// dependency, whose install name is the same.
    loader_plugin: PathBuf,
    loader_dep: PathBuf,
    /// A plugin importing `@rpath/libimport_dep.dylib` with a run path of
    /// `@loader_path/deps`.
    sub_plugin: PathBuf,
    /// The `@rpath/` dependency again, its own install name another.
    other_id_dep: PathBuf,
}

impl Fixtures {
    fn build(cc: &Path) -> Fixtures {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let sources = manifest.join("tests/c_consumer");
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("import_search");
        let _ = std::fs::remove_dir_all(&root);
        let build = root.join("build");
        std::fs::create_dir_all(&build).unwrap();

        let try_compile = |out: &Path, source: &str, extra: &[&str]| -> Result<(), String> {
            let mut command = c_compiler::command(cc);
            command.args(["-shared", "-std=c11", "-Wall", "-Wextra", "-Werror"]);
            if !cfg!(windows) {
                command.arg("-fPIC");
            }
            command
                .arg("-I")
                .arg(manifest.join("include"))
                .arg("-o")
                .arg(out)
                .arg(sources.join(source))
                .args(extra);
            let done = command.output().expect("the compiler runs");
            if done.status.success() {
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&done.stderr).into_owned())
            }
        };
        let compile = |out: &Path, source: &str, extra: &[&str]| {
            if let Err(why) = try_compile(out, source, extra) {
                panic!("{source} did not build:\n{why}");
            }
        };
        // clang names the import library after the DLL, `.lib`; a MinGW
        // compiler writes none and links the DLL itself.
        let link_to = |dll: &Path| -> String {
            let implib = dll.with_extension("lib");
            let link = if implib.is_file() {
                implib
            } else {
                dll.to_path_buf()
            };
            link.to_str().unwrap().to_string()
        };

        let dep = build.join(dll("import_dep"));
        // A Mach-O library is imported by the name it records for itself:
        // `@rpath/...` leaves where to look to the importer, as an ELF
        // SONAME does, rather than the path it was built at.
        // An ELF library is found by its `DT_SONAME` among those already
        // loaded, so each says its own file name.
        let install_name = ["-Wl,-install_name,@rpath/libimport_dep.dylib"];
        let soname = ["-Wl,-soname,libimport_dep.so"];
        let dep_args: &[&str] = if cfg!(target_os = "macos") {
            &install_name
        } else if cfg!(windows) {
            &[]
        } else {
            &soname
        };
        compile(&dep, "import_dep.c", dep_args);
        let plugin = build.join(dll("import_plugin"));
        if !cfg!(windows) {
            let link = format!("-L{}", build.display());
            compile(&plugin, "import_plugin.c", &[&link, "-limport_dep"]);
            let dir = build.join("origin");
            std::fs::create_dir_all(&dir).unwrap();
            let out = dir.join(dll("import_plugin"));
            let own_directory = if cfg!(target_os = "macos") {
                "-Wl,-rpath,@loader_path"
            } else {
                "-Wl,-rpath,$ORIGIN"
            };
            compile(
                &out,
                "import_plugin.c",
                &[&link, "-limport_dep", own_directory],
            );
            // The dependency importing a second one from its own directory.
            let second = build.join(dll("import_dep2"));
            let second_soname = ["-Wl,-soname,libimport_dep2.so"];
            let second_args: &[&str] = if cfg!(target_os = "macos") {
                &["-Wl,-install_name,@rpath/libimport_dep2.dylib"]
            } else {
                &second_soname
            };
            let mut args = vec!["-DIMPORT_DEP_SECOND"];
            args.extend_from_slice(second_args);
            compile(&second, "import_dep.c", &args);
            let chain_dir = build.join("origin_chain");
            std::fs::create_dir_all(&chain_dir).unwrap();
            let chain = chain_dir.join(dll("import_dep"));
            let mut args = vec!["-DIMPORT_DEP_CHAIN", &link, "-limport_dep2", own_directory];
            args.extend_from_slice(dep_args);
            compile(&chain, "import_dep.c", &args);
            let macho = cfg!(target_os = "macos").then(|| {
                let sub = |name: &str| {
                    let dir = build.join(name);
                    std::fs::create_dir_all(&dir).unwrap();
                    dir
                };
                let dir = sub("loader_dep");
                let loader_dep = dir.join(dll("import_dep"));
                compile(
                    &loader_dep,
                    "import_dep.c",
                    &["-Wl,-install_name,@loader_path/libimport_dep.dylib"],
                );
                let loader_plugin = sub("loader_plugin").join(dll("import_plugin"));
                let from_there = format!("-L{}", dir.display());
                compile(
                    &loader_plugin,
                    "import_plugin.c",
                    &[&from_there, "-limport_dep"],
                );
                let sub_plugin = sub("sub_plugin").join(dll("import_plugin"));
                compile(
                    &sub_plugin,
                    "import_plugin.c",
                    &[&link, "-limport_dep", "-Wl,-rpath,@loader_path/deps"],
                );
                let other_id_dep = sub("other_id_dep").join(dll("import_dep"));
                compile(
                    &other_id_dep,
                    "import_dep.c",
                    &["-Wl,-install_name,/nowhere/libimport_dep.dylib"],
                );
                Macho {
                    loader_plugin,
                    loader_dep,
                    sub_plugin,
                    other_id_dep,
                }
            });
            return Fixtures {
                root,
                dep,
                plugin,
                macho,
                origin_chain: Some((chain, second)),
                refusing_dep: None,
                second_dep: None,
                plugin_two: None,
                plugin_unloads: None,
                plugin_delay: None,
                forwarding: None,
                chain_dep: None,
                fake_system: None,
                origin_plugin: Some(out),
            };
        }
        compile(&plugin, "import_plugin.c", &[&link_to(&dep)]);
        let dir = build.join("refusing");
        std::fs::create_dir_all(&dir).unwrap();
        let refusing_dep = dir.join(dll("import_dep"));
        compile(&refusing_dep, "import_dep.c", &["-DIMPORT_DEP_REFUSES"]);
        let second_dep = build.join(dll("import_dep2"));
        compile(&second_dep, "import_dep.c", &["-DIMPORT_DEP_SECOND"]);
        let dir = build.join("two");
        std::fs::create_dir_all(&dir).unwrap();
        let plugin_two = dir.join(dll("import_plugin"));
        compile(
            &plugin_two,
            "import_plugin.c",
            &["-DIMPORT_PLUGIN_TWO", &link_to(&dep), &link_to(&second_dep)],
        );
        let dir = build.join("unloads");
        std::fs::create_dir_all(&dir).unwrap();
        let plugin_unloads = dir.join(dll("import_plugin"));
        compile(
            &plugin_unloads,
            "import_plugin.c",
            &["-DIMPORT_PLUGIN_LIBRARY", &link_to(&dep)],
        );
        let delay_build = |sub: &str, extra: &[&str]| -> Result<PathBuf, String> {
            let dir = build.join(sub);
            std::fs::create_dir_all(&dir).unwrap();
            let out = dir.join(dll("import_plugin"));
            let link = link_to(&dep);
            let mut args = vec!["-DIMPORT_PLUGIN_DELAY", &link];
            args.extend_from_slice(extra);
            args.extend(["-Wl,/DELAYLOAD:import_dep.dll", "-Wl,delayimp.lib"]);
            try_compile(&out, "import_plugin.c", &args).map(|()| out)
        };
        let plugin_delay = match (
            delay_build("delay", &[]),
            delay_build("delay_dir", &["-DIMPORT_PLUGIN_OWN_DIR"]),
        ) {
            (Ok(plain), Ok(own_dir)) => Some((plain, own_dir)),
            (Err(why), _) | (_, Err(why)) => {
                println!("skipped: the delay-load cases; no delay-load import built:\n{why}");
                None
            }
        };
        let dir = build.join("chain");
        std::fs::create_dir_all(&dir).unwrap();
        let chain_dep = dir.join(dll("import_dep"));
        compile(
            &chain_dep,
            "import_dep.c",
            &["-DIMPORT_DEP_CHAIN", &link_to(&second_dep)],
        );
        let dir = build.join("system");
        std::fs::create_dir_all(&dir).unwrap();
        let fake_system = dir.join("kernel32.dll");
        std::fs::copy(&dep, &fake_system).unwrap();
        let forwarding_dep = build.join(dll("import_fwd"));
        let dir = build.join("forwarded");
        std::fs::create_dir_all(&dir).unwrap();
        let plugin_forwarded = dir.join(dll("import_plugin"));
        let forwarding = try_compile(&forwarding_dep, "import_dep.c", &["-DIMPORT_DEP_FORWARDS"])
            .and_then(|()| {
                try_compile(
                    &plugin_forwarded,
                    "import_plugin.c",
                    &[&link_to(&forwarding_dep)],
                )
            });
        let forwarding = match forwarding {
            Ok(()) => Some((forwarding_dep, plugin_forwarded)),
            Err(why) => {
                println!("skipped: the forwarding cases; this linker wrote no forwarder:\n{why}");
                None
            }
        };
        Fixtures {
            root,
            dep,
            plugin,
            refusing_dep: Some(refusing_dep),
            second_dep: Some(second_dep),
            plugin_two: Some(plugin_two),
            plugin_unloads: Some(plugin_unloads),
            plugin_delay,
            forwarding,
            chain_dep: Some(chain_dep),
            fake_system: Some(fake_system),
            origin_plugin: None,
            origin_chain: None,
            macho: None,
        }
    }
}

/// One placement of the files, and the answers expected under it. Each
/// file is copied under its own name.
#[derive(Clone, Copy)]
struct Case<'a> {
    name: &'static str,
    plugin: &'a Path,
    /// Beside the plugin, beside the host, in the current directory, in a
    /// directory on `PATH`, in a directory the source's `import_dirs`
    /// names (added only when it holds something).
    beside: &'a [&'a Path],
    host_dir: &'a [&'a Path],
    cwd: &'a [&'a Path],
    on_path: &'a [&'a Path],
    dirs: &'a [&'a Path],
    /// `dirs` given relative to the plugin's directory, and placed there.
    relative_dirs: bool,
    /// In a directory the host adds with `AddDllDirectory`.
    added: &'a [&'a Path],
    /// A library `unload` must have let go.
    released: Option<&'a str>,
    /// A copy the host loads itself before the plugin, from elsewhere.
    preload: Option<&'a Path>,
    /// More arguments for the child, `{case}` standing for the case's
    /// directory: a verified load's.
    verify: &'a [&'a str],
}

/// What a child's verified load printed besides its answer.
#[derive(Debug, Default, PartialEq, Eq)]
struct Shown {
    /// The initialisers that ran, in order.
    marks: Vec<String>,
    /// `role:directory/file` for each file the check was shown, in order.
    checked: Vec<String>,
    /// The allowances a library that loaded reports, if one did.
    allowances: Option<Vec<String>>,
}

impl Shown {
    fn read(stdout: &str) -> Shown {
        let list = |line: &str| -> Vec<String> {
            line.split(',')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        };
        let mut shown = Shown::default();
        for line in stdout.lines() {
            if let Some(rest) = line.strip_prefix("marks=") {
                shown.marks = list(rest);
            } else if let Some(rest) = line.strip_prefix("checked=") {
                shown.checked = list(rest);
            } else if let Some(rest) = line.strip_prefix("allowances=") {
                shown.allowances = Some(list(rest));
            }
        }
        shown
    }
}

impl Case<'_> {
    /// Places the files and runs the child: `Ok(None)` when it mapped,
    /// `Ok(Some(reason))` when it was refused.
    fn run(&self, root: &Path, search: &str, action: &str) -> Result<Option<String>, String> {
        self.run_showing(root, search, action)
            .map(|(answer, _)| answer)
    }

    /// [`run`](Case::run), with what a verified child printed besides.
    fn run_showing(
        &self,
        root: &Path,
        search: &str,
        action: &str,
    ) -> Result<(Option<String>, Shown), String> {
        let dir = root.join(format!("{}-{search}-{action}", self.name));
        assert!(!dir.exists(), "two cases are named {}", self.name);
        let place = |sub: &str, files: &[&Path]| -> PathBuf {
            let at = dir.join(sub);
            std::fs::create_dir_all(&at).unwrap();
            for file in files {
                std::fs::copy(file, at.join(file.file_name().unwrap())).unwrap();
            }
            at
        };
        let plugin_dir = place("plugin", self.beside);
        let plugin = plugin_dir.join(dll("import_plugin"));
        std::fs::copy(self.plugin, &plugin).unwrap();
        let host_dir = place("host", self.host_dir);
        let cwd = place("cwd", self.cwd);
        let on_path = place("path", self.on_path);
        let dirs = if self.relative_dirs {
            place("plugin/deps", self.dirs)
        } else {
            place("dirs", self.dirs)
        };
        let added = place("added", self.added);

        let host = host_dir.join(format!(
            "import_search_host{}",
            std::env::consts::EXE_SUFFIX
        ));
        std::fs::copy(std::env::current_exe().unwrap(), &host).unwrap();
        // Windows looks on PATH, dyld on DYLD_LIBRARY_PATH, an ELF loader
        // on LD_LIBRARY_PATH.
        let variable = if cfg!(windows) {
            "PATH"
        } else if cfg!(target_os = "macos") {
            "DYLD_LIBRARY_PATH"
        } else {
            "LD_LIBRARY_PATH"
        };
        let mut paths = vec![on_path];
        paths.extend(std::env::split_paths(
            &std::env::var_os(variable).unwrap_or_default(),
        ));
        let mut command = Command::new(&host);
        command
            .args(["child", search, action])
            .arg(&plugin)
            .current_dir(&cwd)
            .env(variable, std::env::join_paths(paths).unwrap())
            .env("GUATIAO_IMPORT_MARKER", dir.join("marks.txt"));
        for extra in self.verify {
            command.arg(extra.replace("{case}", &dir.display().to_string()));
        }
        if let Some(preload) = self.preload {
            command.arg(format!("preload={}", preload.display()));
        }
        if self.relative_dirs {
            command.arg("dir=deps");
        } else if !self.dirs.is_empty() {
            command.arg(format!("dir={}", dirs.display()));
        }
        if !self.added.is_empty() {
            command.arg(format!("added={}", added.display()));
        }
        if let Some(name) = self.released {
            command.arg(format!("released={name}"));
        }
        let out = command.output().expect("the host copy runs");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let line = stdout.lines().last().unwrap_or("").to_string();
        if !out.status.success() {
            return Err(format!(
                "the child failed: {line}\n{}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        let shown = Shown::read(&stdout);
        if line == "mapped" {
            Ok((None, shown))
        } else if let Some(reason) = line.strip_prefix("refused: ") {
            println!("  {}-{search}-{action}: {line}", self.name);
            Ok((Some(reason.to_string()), shown))
        } else {
            Err(line)
        }
    }

    /// Checks a verified child's answer under `search`, for each action:
    /// mapped or refused saying `says`, the initialisers that ran, and the
    /// files the check was shown after the file itself (`library:` or
    /// `source:` `plugin/<plugin>`, by action).
    #[allow(clippy::too_many_arguments)]
    fn expect_verified(
        &self,
        root: &Path,
        search: &str,
        actions: &[&str],
        mapped: bool,
        says: &str,
        expected: &Shown,
        failures: &mut Vec<String>,
    ) {
        for action in actions {
            let what = format!("{} under {search} ({action})", self.name);
            let role = if *action == "source" {
                "source"
            } else {
                "library"
            };
            let mut want = Shown {
                marks: expected.marks.clone(),
                checked: vec![format!("{role}:plugin/{}", dll("import_plugin"))],
                allowances: expected.allowances.clone(),
            };
            want.checked.extend(expected.checked.iter().cloned());
            match self.run_showing(root, search, action) {
                Ok((answer, shown)) => {
                    match (&answer, mapped) {
                        (None, true) => {}
                        (Some(reason), false) if reason.contains(says) => {}
                        _ => failures.push(format!(
                            "{what}: {answer:?}, expected mapped {mapped} saying {says:?}"
                        )),
                    }
                    if shown != want {
                        failures.push(format!("{what}: showed {shown:?}, expected {want:?}"));
                    }
                }
                Err(why) => failures.push(format!("{what}: {why}")),
            }
        }
    }

    /// Checks the answer under one search, for each action; a refusal's
    /// reason must contain `says`.
    fn expect_saying_for(
        &self,
        root: &Path,
        search: &str,
        actions: &[&str],
        mapped: bool,
        says: &str,
        failures: &mut Vec<String>,
    ) {
        for action in actions {
            let what = format!("{} under {search} ({action})", self.name);
            match self.run(root, search, action) {
                Ok(None) if mapped => {}
                Ok(Some(reason)) if !mapped => {
                    if !reason.contains(says) {
                        failures.push(format!(
                            "{what}: the reason does not say {says:?}: {reason}"
                        ));
                    }
                }
                Ok(answer) => {
                    failures.push(format!("{what}: {answer:?}, expected mapped {mapped}"))
                }
                Err(why) => failures.push(format!("{what}: {why}")),
            }
        }
    }

    fn expect_saying(
        &self,
        root: &Path,
        search: &str,
        mapped: bool,
        says: &str,
        failures: &mut Vec<String>,
    ) {
        self.expect_saying_for(root, search, &["load", "source"], mapped, says, failures);
    }

    fn expect(&self, root: &Path, search: &str, mapped: bool, failures: &mut Vec<String>) {
        self.expect_saying(root, search, mapped, "", failures);
    }
}

fn windows_cases(f: &Fixtures) -> Vec<String> {
    let mut failures = Vec::new();
    let dep: &Path = &f.dep;
    let refusing: &Path = f.refusing_dep.as_deref().expect("built on Windows");
    let second: &Path = f.second_dep.as_deref().expect("built on Windows");
    let case = |name| Case {
        name,
        plugin: &f.plugin,
        beside: &[],
        host_dir: &[],
        cwd: &[],
        on_path: &[],
        dirs: &[],
        relative_dirs: false,
        added: &[],
        released: None,
        preload: None,
        verify: &[],
    };

    // A plugin shipped in a directory of its own beside what it imports.
    let beside = Case {
        beside: &[dep],
        ..case("beside")
    };
    beside.expect(&f.root, "library", true, &mut failures);
    beside.expect(&f.root, "path", true, &mut failures);

    // What it imports is only in the current directory, or only on PATH:
    // found only when the host names `path`.
    let cwd = Case {
        cwd: &[dep],
        ..case("cwd")
    };
    cwd.expect(&f.root, "library", false, &mut failures);
    cwd.expect(&f.root, "path", true, &mut failures);
    let on_path = Case {
        on_path: &[dep],
        ..case("on_path")
    };
    on_path.expect(&f.root, "library", false, &mut failures);
    on_path.expect(&f.root, "path", true, &mut failures);

    // Beside the host's executable, or already loaded by the host.
    let host_dir = Case {
        host_dir: &[dep],
        ..case("host_dir")
    };
    host_dir.expect(&f.root, "library", true, &mut failures);
    let preloaded = Case {
        preload: Some(dep),
        ..case("preloaded")
    };
    preloaded.expect(&f.root, "library", true, &mut failures);

    // A copy beside the plugin wins over copies in the current directory
    // and on PATH, under either search.
    let beside_wins = Case {
        beside: &[dep],
        cwd: &[refusing],
        on_path: &[refusing],
        ..case("beside_wins")
    };
    beside_wins.expect(&f.root, "library", true, &mut failures);
    beside_wins.expect(&f.root, "path", true, &mut failures);

    // Only what is missing comes from the wider search: one import beside
    // the host, the other only on PATH, a copy of the first that refuses
    // to start in the current directory and on PATH. Windows' standard
    // search would take the first from the current directory.
    let only_the_missing = Case {
        plugin: f.plugin_two.as_deref().expect("built on Windows"),
        host_dir: &[dep],
        on_path: &[second, refusing],
        cwd: &[refusing],
        ..case("only_the_missing")
    };
    only_the_missing.expect(&f.root, "path", true, &mut failures);
    only_the_missing.expect_saying(&f.root, "library", false, "import_dep2.dll", &mut failures);

    // A source file's `import_dirs`: looked in for a missing import under
    // either search, before anything `path` adds.
    let in_dirs = Case {
        dirs: &[dep],
        on_path: &[refusing],
        ..case("in_dirs")
    };
    for search in ["library", "path"] {
        in_dirs.expect_saying_for(&f.root, search, &["source"], true, "", &mut failures);
    }
    // A library loaded from there that forwards to another beside it, as
    // `python3.dll` does to `python3XX.dll`.
    if let Some((forwarding, plugin)) = &f.forwarding {
        let forwarded = Case {
            plugin,
            dirs: &[forwarding, dep],
            ..case("forwarded")
        };
        forwarded.expect_saying_for(&f.root, "library", &["source"], true, "", &mut failures);
        let not_given = Case {
            plugin,
            cwd: &[forwarding, dep],
            ..case("forwarded_not_given")
        };
        not_given.expect_saying_for(
            &f.root,
            "library",
            &["source"],
            false,
            "import_fwd.dll",
            &mut failures,
        );
    }

    // A directory the host added holds one import, PATH the other and a
    // copy of the first that refuses to start: only the second comes from
    // PATH, and `import_dirs` holding that copy does not win either.
    let added = Case {
        plugin: f.plugin_two.as_deref().expect("built on Windows"),
        added: &[dep],
        on_path: &[second, refusing],
        ..case("added")
    };
    added.expect_saying_for(
        &f.root,
        "path",
        &["load", "source"],
        true,
        "",
        &mut failures,
    );
    let added_dirs = Case {
        plugin: f.plugin_two.as_deref().expect("built on Windows"),
        added: &[dep],
        dirs: &[second, refusing],
        ..case("added_dirs")
    };
    added_dirs.expect_saying_for(&f.root, "library", &["source"], true, "", &mut failures);

    // `import_dirs` relative to the source file's own directory.
    let relative = Case {
        dirs: &[dep],
        relative_dirs: true,
        ..case("relative_dirs")
    };
    relative.expect_saying_for(&f.root, "library", &["source"], true, "", &mut failures);

    // What a file was missing and was taken from PATH goes with the file.
    let released = Case {
        plugin: f.plugin_unloads.as_deref().expect("built on Windows"),
        on_path: &[dep],
        released: Some("import_dep.dll"),
        ..case("released")
    };
    released.expect_saying_for(&f.root, "path", &["unload"], true, "", &mut failures);

    // Nowhere at all: refused, the reason naming the loader's own words,
    // the import and, under the default, where it did not look.
    let nowhere = case("nowhere");
    nowhere.expect_saying(&f.root, "library", false, "PATH", &mut failures);
    nowhere.expect_saying(&f.root, "path", false, "os error 126", &mut failures);
    let nowhere_named = case("nowhere_named");
    nowhere_named.expect_saying(&f.root, "library", false, "import_dep.dll", &mut failures);
    nowhere_named.expect_saying(&f.root, "path", false, "import_dep.dll", &mut failures);

    failures.extend(windows_verified_cases(f, case));
    failures
}

/// Under a verified load, each import mapped first is held, shown to the
/// check as an import where it was found, and mapped from there; a refused
/// one maps nothing, the file included.
fn windows_verified_cases<'a>(
    f: &'a Fixtures,
    case: impl Fn(&'static str) -> Case<'a>,
) -> Vec<String> {
    let mut failures = Vec::new();
    let dep: &Path = &f.dep;
    let second: &Path = f.second_dep.as_deref().expect("built on Windows");
    let strings = |items: &[&str]| -> Vec<String> { items.iter().map(|s| s.to_string()).collect() };
    let shown = |marks: &[&str], checked: &[&str]| Shown {
        marks: strings(marks),
        checked: strings(checked),
        allowances: None,
    };
    let held = ["verify=held"];
    let both = ["load", "source"];

    // Found on PATH under `path`: checked as an import, then mapped, its
    // initialiser before the plugin's.
    let on_path = Case {
        on_path: &[dep],
        verify: &held,
        ..case("verified_on_path")
    };
    let accepted = shown(
        &["import_dep", "import_plugin"],
        &["import:path/import_dep.dll"],
    );
    on_path.expect_verified(&f.root, "path", &both, true, "", &accepted, &mut failures);

    // Refused: nothing of it or of the plugin ran.
    let refused = Case {
        on_path: &[dep],
        verify: &["verify=held", "refuse=import_dep.dll"],
        ..case("verified_refused")
    };
    refused.expect_verified(
        &f.root,
        "path",
        &both,
        false,
        "import_dep.dll is not pinned",
        &shown(&[], &["import:path/import_dep.dll"]),
        &mut failures,
    );

    // From a source file's `import_dirs`.
    let in_dirs = Case {
        dirs: &[dep],
        verify: &held,
        ..case("verified_in_dirs")
    };
    in_dirs.expect_verified(
        &f.root,
        "library",
        &["source"],
        true,
        "",
        &shown(
            &["import_dep", "import_plugin"],
            &["import:dirs/import_dep.dll"],
        ),
        &mut failures,
    );

    // Under a copy the file is copied and its import still held in place.
    let copied = Case {
        on_path: &[dep],
        verify: &["verify=copy:{case}/copies"],
        ..case("verified_copy")
    };
    copied.expect_verified(&f.root, "path", &both, true, "", &accepted, &mut failures);

    // Only what the narrow search leaves missing is shown: the import a
    // directory the host added holds is the loader's own. Refusing the
    // other leaves both unrun, though the loader found the first.
    let two = Case {
        plugin: f.plugin_two.as_deref().expect("built on Windows"),
        added: &[dep],
        on_path: &[second],
        verify: &["verify=held", "refuse=import_dep2.dll"],
        ..case("verified_only_the_missing")
    };
    two.expect_verified(
        &f.root,
        "path",
        &both,
        false,
        "import_dep2.dll is not pinned",
        &shown(&[], &["import:path/import_dep2.dll"]),
        &mut failures,
    );

    // What an import forwards to is shown too, and every file is checked
    // before the first is mapped: the forwarder accepted, its target
    // refused, neither runs.
    if let Some((forwarding, plugin)) = &f.forwarding {
        let forwarded = Case {
            plugin,
            dirs: &[forwarding, dep],
            verify: &held,
            ..case("verified_forwarded")
        };
        let both_checked = ["import:dirs/import_fwd.dll", "import:dirs/import_dep.dll"];
        forwarded.expect_verified(
            &f.root,
            "library",
            &["source"],
            true,
            "",
            &shown(
                &["import_dep", "import_fwd", "import_plugin"],
                &both_checked,
            ),
            &mut failures,
        );
        let target_refused = Case {
            verify: &["verify=held", "refuse=import_dep.dll"],
            ..forwarded
        };
        let target_refused = Case {
            name: "verified_forward_refused",
            ..target_refused
        };
        target_refused.expect_verified(
            &f.root,
            "library",
            &["source"],
            false,
            "import_dep.dll is not pinned",
            &shown(&[], &both_checked),
            &mut failures,
        );
    }

    // What the narrow search takes from the plugin's own directory is
    // shown too, before the plugin is mapped, under either placement.
    let beside = Case {
        beside: &[dep],
        verify: &held,
        ..case("verified_beside")
    };
    beside.expect_verified(
        &f.root,
        "library",
        &both,
        true,
        "",
        &shown(
            &["import_dep", "import_plugin"],
            &["import:plugin/import_dep.dll"],
        ),
        &mut failures,
    );
    let beside_copied = Case {
        verify: &["verify=copy:{case}/copies"],
        ..case("verified_beside_copy")
    };
    let beside_copied = Case {
        beside: &[dep],
        ..beside_copied
    };
    beside_copied.expect_verified(
        &f.root,
        "library",
        &both,
        true,
        "",
        &shown(
            &["import_dep", "import_plugin"],
            &["import:plugin/import_dep.dll"],
        ),
        &mut failures,
    );
    // Refused, nothing of it or the plugin ran, and the reason names it.
    for (name, verify) in [
        (
            "verified_beside_refused",
            ["verify=held", "refuse=import_dep.dll"],
        ),
        (
            "verified_beside_copy_refused",
            ["verify=copy:{case}/copies", "refuse=import_dep.dll"],
        ),
    ] {
        let refused = Case {
            beside: &[dep],
            verify: &verify,
            ..case(name)
        };
        refused.expect_verified(
            &f.root,
            "library",
            &both,
            false,
            "import_dep.dll is not pinned",
            &shown(&[], &["import:plugin/import_dep.dll"]),
            &mut failures,
        );
    }
    // An import's own import beside it is shown, and mapped first.
    let chain: &Path = f.chain_dep.as_deref().expect("built on Windows");
    let chained = Case {
        beside: &[chain, second],
        verify: &held,
        ..case("verified_beside_chain")
    };
    let both_checked = [
        "import:plugin/import_dep.dll",
        "import:plugin/import_dep2.dll",
    ];
    chained.expect_verified(
        &f.root,
        "library",
        &both,
        true,
        "",
        &shown(
            &["import_dep2", "import_dep", "import_plugin"],
            &both_checked,
        ),
        &mut failures,
    );
    let chain_refused = Case {
        verify: &["verify=held", "refuse=import_dep2.dll"],
        ..case("verified_beside_chain_refused")
    };
    let chain_refused = Case {
        beside: &[chain, second],
        ..chain_refused
    };
    chain_refused.expect_verified(
        &f.root,
        "library",
        &both,
        false,
        "import_dep2.dll is not pinned",
        &shown(&[], &both_checked),
        &mut failures,
    );
    // What an import beside it forwards to, beside it too.
    if let Some((forwarding, plugin)) = &f.forwarding {
        let forwarded = Case {
            plugin,
            beside: &[forwarding, dep],
            verify: &["verify=held", "refuse=import_dep.dll"],
            ..case("verified_beside_forward_refused")
        };
        let both_checked = [
            "import:plugin/import_fwd.dll",
            "import:plugin/import_dep.dll",
        ];
        forwarded.expect_verified(
            &f.root,
            "library",
            &both,
            false,
            "import_dep.dll is not pinned",
            &shown(&[], &both_checked),
            &mut failures,
        );
        let accepted = Case {
            verify: &held,
            name: "verified_beside_forward",
            ..forwarded
        };
        accepted.expect_verified(
            &f.root,
            "library",
            &both,
            true,
            "",
            &shown(
                &["import_dep", "import_fwd", "import_plugin"],
                &both_checked,
            ),
            &mut failures,
        );
    }
    // A library the host already loaded answers for its name: the file
    // beside the plugin is not shown, and not mapped.
    let loaded = Case {
        beside: &[dep],
        preload: Some(dep),
        verify: &held,
        ..case("verified_beside_loaded")
    };
    loaded.expect_verified(
        &f.root,
        "library",
        &both,
        true,
        "",
        &shown(&["import_dep", "import_plugin"], &[]),
        &mut failures,
    );
    // A file named for a system library, which is loaded already, is not
    // what the plugin binds to, so it is not shown either.
    let system = Case {
        beside: &[f.fake_system.as_deref().expect("built on Windows")],
        verify: &held,
        ..case("verified_beside_system")
    };
    let system = Case {
        on_path: &[dep],
        ..system
    };
    system.expect_verified(
        &f.root,
        "path",
        &both,
        true,
        "",
        &shown(
            &["import_dep", "import_plugin"],
            &["import:path/import_dep.dll"],
        ),
        &mut failures,
    );

    // A delay-loaded import counts as an import: the file beside the
    // plugin is shown to the check, held and mapped first, then let go like
    // the others. The loader's delay-load helper does not look beside the
    // plugin, so unless the plugin adds its directory to the search it asks
    // for the file in vain; refused, nothing of it or the plugin ran.
    if let Some((delayed, own_dir)) = f.plugin_delay.as_ref() {
        let checked = ["import:plugin/import_dep.dll"];
        let beside = Case {
            plugin: delayed,
            beside: &[dep],
            verify: &held,
            ..case("verified_delay_beside")
        };
        beside.expect_verified(
            &f.root,
            "library",
            &both,
            true,
            "",
            &shown(
                &["import_dep", "import_plugin", "import_plugin_delay_failed"],
                &checked,
            ),
            &mut failures,
        );
        let refused = Case {
            verify: &["verify=held", "refuse=import_dep.dll"],
            name: "verified_delay_beside_refused",
            ..beside
        };
        refused.expect_verified(
            &f.root,
            "library",
            &both,
            false,
            "import_dep.dll is not pinned",
            &shown(&[], &checked),
            &mut failures,
        );
        // The plugin adds its own directory: the call loads the file that
        // was checked and is still held, so its initialiser runs again.
        let searched = Case {
            plugin: own_dir,
            name: "verified_delay_own_dir",
            ..beside
        };
        searched.expect_verified(
            &f.root,
            "library",
            &both,
            true,
            "",
            &shown(&["import_dep", "import_plugin", "import_dep"], &checked),
            &mut failures,
        );
        // What the helper finds by the standard search alone (here PATH)
        // is a runtime load the check is not shown.
        let on_path = Case {
            beside: &[],
            on_path: &[dep],
            name: "verified_delay_on_path",
            ..beside
        };
        on_path.expect_verified(
            &f.root,
            "library",
            &both,
            true,
            "",
            &shown(&["import_plugin", "import_dep"], &[]),
            &mut failures,
        );
    }

    // An import another handle writes cannot be held: strictly the load is
    // unverifiable before the import is shown; with `unheld` it is read,
    // checked (the check lets the writer go), mapped by its path, and the
    // library reports the allowance.
    let unloads = f.plugin_unloads.as_deref().expect("built on Windows");
    let writer = "writer={case}/path/import_dep.dll";
    let strict = Case {
        plugin: unloads,
        on_path: &[dep],
        verify: &["verify=held", writer],
        ..case("verified_unheld_strict")
    };
    strict.expect_verified(
        &f.root,
        "path",
        &["load"],
        false,
        "`unheld`",
        &shown(&[], &[]),
        &mut failures,
    );
    let allowed = Case {
        verify: &["verify=held", "allow=unheld", writer],
        name: "verified_unheld_allowed",
        ..strict
    };
    allowed.expect_verified(
        &f.root,
        "path",
        &["load"],
        true,
        "",
        &Shown {
            allowances: Some(strings(&["unheld"])),
            ..accepted
        },
        &mut failures,
    );
    failures
}

fn unix_cases(f: &Fixtures) -> Vec<String> {
    let mut failures = Vec::new();
    let origin = f.origin_plugin.as_deref().expect("built on unix");
    let dep: &Path = &f.dep;
    // Its own directory in its run path (`$ORIGIN`, `@loader_path`): found
    // there, either way.
    let with_origin = Case {
        name: "origin",
        plugin: origin,
        beside: &[dep],
        host_dir: &[],
        cwd: &[],
        on_path: &[],
        dirs: &[],
        relative_dirs: false,
        added: &[],
        released: None,
        preload: None,
        verify: &[],
    };
    with_origin.expect(&f.root, "library", true, &mut failures);
    with_origin.expect(&f.root, "path", true, &mut failures);
    // No run path: the dynamic loader does not look beside the library,
    // and the setting changes nothing.
    let without = Case {
        name: "no_runpath",
        plugin: &f.plugin,
        ..with_origin
    };
    without.expect(&f.root, "library", false, &mut failures);
    without.expect(&f.root, "path", false, &mut failures);
    // Nor in the current directory; the loader's variable is searched.
    let in_cwd = Case {
        name: "cwd",
        beside: &[],
        cwd: &[dep],
        ..without
    };
    in_cwd.expect(&f.root, "library", false, &mut failures);
    in_cwd.expect(&f.root, "path", false, &mut failures);
    let on_library_path = Case {
        name: "loader_variable",
        cwd: &[],
        on_path: &[dep],
        ..in_cwd
    };
    on_library_path.expect(&f.root, "library", true, &mut failures);
    on_library_path.expect(&f.root, "path", true, &mut failures);
    // A source file's `import_dirs` hold what the loader leaves missing
    // (not on macOS, which ignores them); a library file has none.
    let in_dirs = Case {
        name: "in_dirs",
        on_path: &[],
        dirs: &[dep],
        ..on_library_path
    };
    let honoured = !cfg!(target_os = "macos");
    for search in ["library", "path"] {
        in_dirs.expect_saying_for(&f.root, search, &["source"], honoured, "", &mut failures);
    }
    in_dirs.expect_saying_for(&f.root, "library", &["load"], false, "", &mut failures);
    // Where the directory holds nothing, the loader's own words say so.
    let empty_dirs = Case {
        name: "in_dirs_without_it",
        dirs: &[f.plugin.as_path()],
        ..in_dirs
    };
    empty_dirs.expect_saying_for(
        &f.root,
        "library",
        &["source"],
        false,
        &dll("import_dep"),
        &mut failures,
    );

    // A verified load shows the check the file alone: the loader finds
    // what it imports by itself.
    let placement = if cfg!(target_os = "linux") {
        "verify=held"
    } else {
        "verify=copy:{case}/copies"
    };
    let verified = Case {
        name: "verified_loader_variable",
        verify: &[placement],
        ..on_library_path
    };
    verified.expect_verified(
        &f.root,
        "library",
        &["load", "source"],
        true,
        "",
        &Shown {
            marks: vec!["import_dep".to_string(), "import_plugin".to_string()],
            checked: Vec::new(),
            allowances: None,
        },
        &mut failures,
    );
    if cfg!(any(target_os = "linux", target_os = "macos")) {
        failures.extend(unix_verified_cases(f, with_origin));
    }
    if cfg!(target_os = "linux") {
        failures.extend(linux_import_dirs_cases(f, in_dirs));
    }
    if cfg!(target_os = "macos") {
        failures.extend(macos_verified_cases(f, with_origin));
    }
    failures
}

/// A checked source file whose needed library sits only in `import_dirs`:
/// the file there is shown to the check as an import before it is mapped.
fn linux_import_dirs_cases(f: &Fixtures, in_dirs: Case<'_>) -> Vec<String> {
    let mut failures = Vec::new();
    let (chain, second) = f.origin_chain.as_ref().expect("built on unix");
    let strings = |items: &[&str]| -> Vec<String> { items.iter().map(|s| s.to_string()).collect() };
    let shown = |marks: &[&str], checked: &[&str]| Shown {
        marks: strings(marks),
        checked: strings(checked),
        allowances: None,
    };
    let held = ["verify=held"];
    let copy = ["verify=copy:{case}/copies"];
    let accepted = shown(
        &["import_dep", "import_plugin"],
        &["import:dirs/libimport_dep.so"],
    );
    for (name, verify) in [("verified_dirs", &held), ("verified_dirs_copy", &copy)] {
        let case = Case {
            name,
            verify: verify.as_slice(),
            ..in_dirs
        };
        case.expect_verified(
            &f.root,
            "library",
            &["source"],
            true,
            "",
            &accepted,
            &mut failures,
        );
    }
    // Refused: neither the import nor the file ran.
    for (name, verify) in [
        (
            "verified_dirs_refused",
            ["verify=held", "refuse=libimport_dep.so"],
        ),
        (
            "verified_dirs_copy_refused",
            ["verify=copy:{case}/copies", "refuse=libimport_dep.so"],
        ),
    ] {
        let case = Case {
            name,
            verify: &verify,
            ..in_dirs
        };
        case.expect_verified(
            &f.root,
            "library",
            &["source"],
            false,
            "libimport_dep.so is not pinned",
            &shown(&[], &["import:dirs/libimport_dep.so"]),
            &mut failures,
        );
    }
    // What the import needs from its own directory is shown too.
    let chained = Case {
        name: "verified_dirs_chain",
        dirs: &[chain.as_path(), second.as_path()],
        verify: &held,
        ..in_dirs
    };
    chained.expect_verified(
        &f.root,
        "library",
        &["source"],
        true,
        "",
        &shown(
            &["import_dep2", "import_dep", "import_plugin"],
            &[
                "import:dirs/libimport_dep.so",
                "import:dirs/libimport_dep2.so",
            ],
        ),
        &mut failures,
    );
    // A library already loaded under the name answers for it: nothing in
    // the directory is shown.
    let loaded = Case {
        name: "verified_dirs_loaded",
        preload: Some(f.dep.as_path()),
        verify: &held,
        ..in_dirs
    };
    loaded.expect_verified(
        &f.root,
        "library",
        &["source"],
        true,
        "",
        &shown(&["import_dep", "import_plugin"], &[]),
        &mut failures,
    );
    failures
}

/// A checked library whose run path is `$ORIGIN` (`@loader_path`): the files
/// its needed libraries name, beside it, are shown to the check before it is
/// mapped.
fn unix_verified_cases(f: &Fixtures, origin: Case<'_>) -> Vec<String> {
    let mut failures = Vec::new();
    let dep: &Path = &f.dep;
    let (chain, second) = f.origin_chain.as_ref().expect("built on unix");
    let strings = |items: &[&str]| -> Vec<String> { items.iter().map(|s| s.to_string()).collect() };
    let shown = |marks: &[&str], checked: &[&str]| Shown {
        marks: strings(marks),
        checked: strings(checked),
        allowances: None,
    };
    // Linux holds the file; macOS maps a copy.
    let held = [if cfg!(target_os = "linux") {
        "verify=held"
    } else {
        "verify=copy:{case}/copies"
    }];
    let (dep_file, dep2_file) = (dll("import_dep"), dll("import_dep2"));
    let imported = |file: &str| format!("import:plugin/{file}");
    let (i1, i2) = (imported(&dep_file), imported(&dep2_file));
    let (pinned1, pinned2) = (
        format!("{dep_file} is not pinned"),
        format!("{dep2_file} is not pinned"),
    );
    let (refuse1, refuse2) = (format!("refuse={dep_file}"), format!("refuse={dep2_file}"));
    let (held_refuse1, held_refuse2) = ([held[0], &refuse1], [held[0], &refuse2]);
    let copy_refuse1 = ["verify=copy:{case}/copies", refuse1.as_str()];
    let both = ["load", "source"];
    let case = |name| Case {
        name,
        verify: &held,
        ..origin
    };

    // Held: the import beside the library is shown, then mapped, its
    // initialiser before the library's; the library binds to it.
    let accepted = shown(&["import_dep", "import_plugin"], &[&i1]);
    case("verified_origin").expect_verified(
        &f.root,
        "library",
        &both,
        true,
        "",
        &accepted,
        &mut failures,
    );
    // The search setting changes nothing here.
    case("verified_origin_path").expect_verified(
        &f.root,
        "path",
        &["load"],
        true,
        "",
        &accepted,
        &mut failures,
    );

    // Refused: neither it nor the library ran.
    let refused = Case {
        verify: &held_refuse1,
        ..case("verified_origin_refused")
    };
    refused.expect_verified(
        &f.root,
        "library",
        &both,
        false,
        &pinned1,
        &shown(&[], &[&i1]),
        &mut failures,
    );

    // A copy is bound to the imports of the original's directory too, and
    // they are mapped first.
    let copied = Case {
        verify: &["verify=copy:{case}/copies"],
        ..case("verified_origin_copy")
    };
    copied.expect_verified(
        &f.root,
        "library",
        &both,
        true,
        "",
        &accepted,
        &mut failures,
    );
    let copy_refused = Case {
        verify: &copy_refuse1,
        ..case("verified_origin_copy_refused")
    };
    copy_refused.expect_verified(
        &f.root,
        "library",
        &both,
        false,
        &pinned1,
        &shown(&[], &[&i1]),
        &mut failures,
    );

    // What an import needs from its own directory is shown as well, the
    // import first, and nothing runs when the second is refused.
    let chained = Case {
        beside: &[chain.as_path(), second.as_path()],
        ..case("verified_origin_chain")
    };
    chained.expect_verified(
        &f.root,
        "library",
        &both,
        true,
        "",
        &shown(&["import_dep2", "import_dep", "import_plugin"], &[&i1, &i2]),
        &mut failures,
    );
    let chain_refused = Case {
        verify: &held_refuse2,
        ..case("verified_origin_chain_refused")
    };
    let chain_refused = Case {
        beside: &[chain.as_path(), second.as_path()],
        ..chain_refused
    };
    chain_refused.expect_verified(
        &f.root,
        "library",
        &both,
        false,
        &pinned2,
        &shown(&[], &[&i1, &i2]),
        &mut failures,
    );

    // A library already loaded under the name answers for it: nothing
    // beside the library is shown.
    let loaded = Case {
        preload: Some(dep),
        ..case("verified_origin_loaded")
    };
    loaded.expect_verified(
        &f.root,
        "library",
        &["load"],
        true,
        "",
        &shown(&["import_dep", "import_plugin"], &[]),
        &mut failures,
    );

    // Nothing beside it and nothing else the loader would take: the
    // library does not load, and nothing was shown for the import.
    let missing = Case {
        beside: &[],
        ..case("verified_origin_missing")
    };
    missing.expect_verified(
        &f.root,
        "library",
        &["load"],
        false,
        &dep_file,
        &shown(&[], &[]),
        &mut failures,
    );
    failures
}

/// A checked Mach-O library whose imports are named `@loader_path/...`, or
/// `@rpath/...` with a run path below `@loader_path`: the files beside the
/// original are shown to the check and mapped before the copy dyld opens.
fn macos_verified_cases(f: &Fixtures, origin: Case<'_>) -> Vec<String> {
    let mut failures = Vec::new();
    let m = f.macho.as_ref().expect("built on macOS");
    let dep_file = dll("import_dep");
    let strings = |items: &[&str]| -> Vec<String> { items.iter().map(|s| s.to_string()).collect() };
    let shown = |marks: &[&str], checked: &[&str]| Shown {
        marks: strings(marks),
        checked: strings(checked),
        allowances: None,
    };
    let copy = ["verify=copy:{case}/copies"];
    let refuse = format!("refuse={dep_file}");
    let copy_refuse = [copy[0], refuse.as_str()];
    let pinned = format!("{dep_file} is not pinned");
    let beside = format!("import:plugin/{dep_file}");
    let below = format!("import:deps/{dep_file}");
    let both = ["load", "source"];
    let accepted = shown(&["import_dep", "import_plugin"], &[&beside]);

    // An install name written `@loader_path/...`: dyld matches it by path
    // alone, so the import is mapped where the copy expands it to.
    let named = Case {
        name: "verified_loader_name",
        plugin: &m.loader_plugin,
        beside: &[m.loader_dep.as_path()],
        verify: &copy,
        ..origin
    };
    named.expect_verified(
        &f.root,
        "library",
        &both,
        true,
        "",
        &accepted,
        &mut failures,
    );
    let named_refused = Case {
        name: "verified_loader_name_refused",
        verify: &copy_refuse,
        ..named
    };
    named_refused.expect_verified(
        &f.root,
        "library",
        &both,
        false,
        &pinned,
        &shown(&[], &[&beside]),
        &mut failures,
    );
    let named_missing = Case {
        name: "verified_loader_name_missing",
        beside: &[],
        ..named
    };
    named_missing.expect_verified(
        &f.root,
        "library",
        &["load"],
        false,
        &dep_file,
        &shown(&[], &[]),
        &mut failures,
    );

    // A run path of `@loader_path/deps`: the import is found below the
    // original's directory, and mapped below the copy's.
    let sub = Case {
        name: "verified_rpath_below",
        plugin: &m.sub_plugin,
        beside: &[],
        dirs: &[f.dep.as_path()],
        relative_dirs: true,
        verify: &copy,
        ..origin
    };
    sub.expect_verified(
        &f.root,
        "library",
        &both,
        true,
        "",
        &shown(&["import_dep", "import_plugin"], &[&below]),
        &mut failures,
    );
    // The file beside the library and not in `deps` is not on its run path.
    let sub_missing = Case {
        name: "verified_rpath_below_missing",
        beside: &[f.dep.as_path()],
        dirs: &[],
        relative_dirs: false,
        ..sub
    };
    sub_missing.expect_verified(
        &f.root,
        "library",
        &["load"],
        false,
        &dep_file,
        &shown(&[], &[]),
        &mut failures,
    );

    // The import is found by its place, not by its own install name: one
    // that says another still answers the `@rpath/...` name asked for.
    let other_id = Case {
        name: "verified_other_install_name",
        beside: &[m.other_id_dep.as_path()],
        verify: &copy,
        ..origin
    };
    other_id.expect_verified(
        &f.root,
        "library",
        &both,
        true,
        "",
        &accepted,
        &mut failures,
    );
    failures
}
