# guatiao-source-julia — shipped API header

A guatiao source serving libraries written in Julia. A `cdylib` and
nothing else: no Rust API, nothing links it. A host adds the file with
`add_source_file` and calls `refresh()`; the libraries it serves are
Julia packages written with the Julia binding's `@provider`
(`bindings/julia/Guatiao/AGENTS.md`, "Providers written in Julia"), read
by `Guatiao.library_of`.

Depends on `guatiao` and `guatiao-bridge` (manifests, stamps, refresh and
the source table; Julia is its engine, `ThreadModel::Any`, with the Julia
binding building its own kind tables). Nothing links Julia: libjulia is
opened at run time, when the first library opens. Not published
(`publish = false`); a workspace of its own, so no other build needs a
Julia.

## The C surface

```c
guatiao_status guatiao_source(const guatiao_host_info *host,
                              const guatiao_value *config,      /* a map, or null */
                              const guatiao_source_info **out,  /* kept for the process */
                              guatiao_provider_error *err);
```

As `guatiao.h` declares the entry point of any source file. The file
declares `source=julia`, so `scan_dir` reports it as `Skipped::Source`
and never maps it as a library. The answered table is kept for the
process, as Julia is; adding the file twice adds two sources over the one
Julia.

## Configuration

The file declares its settings as `guatiao_source_settings`
(`include/julia.settings.json`, the schema of `BridgeSettings<JlSettings>`),
which a host reads before it maps the file (`Registry::source_file_settings`);
a configuration that does not fit, a key it does not declare included, is
`GUATIAO_ERR_BAD_VALUE` and starts nothing. Julia loads and runs what it
finds under `dirs`, `manifests`, `load_path` and `project`.

| key | holds | default |
| --- | --- | --- |
| `dirs` | directories whose `*.guatiao` files of type `julia`, and those of their immediate subdirectories, are libraries | none |
| `manifests` | manifest files, listed as well | none |
| `julia` | the Julia installation: its directory, its `bin` or `lib`, or libjulia itself; relative to this file's directory | `JULIA_BINDIR`, else the `julia` on `PATH`, asked for its `Sys.BINDIR` when Julia starts |
| `project` | a Julia project (its directory or `Project.toml`) made active before any package loads, as `julia --project` | none |
| `load_path` | directories put on Julia's `LOAD_PATH`: where `Guatiao` and shared kind packages are | none |
| `library` | the guatiao library the Julia binding calls (`Guatiao.use_library`) | `GUATIAO_LIBRARY`, else this file, which exports the core's C functions |

A `julia` that names no installation, or one built for another
architecture than the process (read from libjulia's header before it is
loaded), or with no system image, refuses the source as it is added
(`GUATIAO_ERR_BAD_VALUE`, naming the path); `JULIA_BINDIR` likewise
(`GUATIAO_ERR_UNSUPPORTED`). No Julia found at all refuses the first
library opened: `no Julia found: name one with the setting julia or
JULIA_BINDIR, or put julia on PATH` (`GUATIAO_ERR_UNSUPPORTED`). Julia
1.10 is the oldest it runs, as the binding.

## A manifest

```toml
type = "julia"
package = "JlGreeter"               # required: loaded with `using`; the library's id
kinds = ["greeter", "counter"]      # required: exactly the kinds its providers serve
paths = ["."]                       # directories holding the package, relative to this file
version = "1.0.0"                   # optional: else the package's Project.toml states it
```

`paths` are directories holding packages (`paths/JlGreeter/Project.toml`),
put on `LOAD_PATH`, or the package directory itself. A dotted `package`
(`Pkg.Sub`) is a module inside a package. Without `version`, the
package's `Project.toml` (or `JuliaProject.toml`) under `paths` is read
through the host for its `version`, without starting Julia; none found is
a refusal naming the paths. A package is served only from its own
`paths`: one Julia loaded from elsewhere is refused, naming both.

## What each slot does

- **`list`**: every manifest, in path order, each once. A candidate's id
  is its `package`, its stamp the manifest's content with the newest
  modification time of a `.jl` or `.toml` file under its `paths` (`test`,
  `docs` and `.git` skipped; at most 10 000 files, 8 levels). Starts no
  Julia.
- **`open`**: starts Julia the first time (below), puts the source's
  `load_path` and the manifest's `paths` on `LOAD_PATH`, loads the package
  (`Base.require`), builds its library with `Guatiao.library_of(module;
  version)` and answers the descriptor the binding built,
  `LocalLibrary::Borrowed`: it lives for the process. Refused
  (`GUATIAO_ERR_BAD_VALUE`) with Julia's own words: a package not found
  (`Package NoSuchPackage not found in current path`), one that raises as
  it loads (`LoadError: ...`), one declaring no `@provider`. A package
  that fails to precompile is refused with Julia's summary (`The following
  1 package failed to precompile`); the package's own error is what the
  precompiling process wrote to this process's stderr. An id no longer
  listed is `GUATIAO_ERR_NOT_FOUND`. The tables are the binding's: a kind
  that grew is served at every generation the package's `@kind` declares,
  each generation's word filled and a slot the provider has no method of
  left null.
- **`close`**: once no source of the process holds the package, runs
  `close(lib)` on Julia's thread, which lets each provider's one instance
  go. Opened again later in the process, the package gets a new library
  with new instances, built from the module Julia keeps; the binding holds
  64 libraries and 256 providers in a process, which each such opening
  uses up.
- **`notes`**: why Julia did not start (subject `julia`), and each package
  whose new version this process cannot load (subject: its id).

## One Julia, on a thread of its own

Julia starts at the first library opened, never when the source is added
or a refresh only lists: libjulia is loaded (on Windows with the altered
search path, and Julia's `bin` put first on the process's `PATH`, where
Julia finds the libraries it ships), `jl_init` runs on a thread this file
starts, `serve.jl` is evaluated into `Main`, and `using Guatiao` runs with
the configuration's `project`, `load_path` and `library`. The thread then
parks in a GC-safe region (`jl_gc_safe_enter`) and leaves it only to run a
request (`open`, `close`). The thread that ran `jl_init` is Julia's first:
left in Julia's unsafe state while it waits outside Julia, a collection
another thread starts would wait for it forever.

A provider's slots are Julia functions (`@cfunction`) the host calls
directly, from any thread: Julia adopts a thread it did not start on its
first call. Calls from several threads run at once.

Julia is never stopped (`jl_atexit_hook` is not called); a process exits
as it would without it.

- **One Julia per process.** A second source added (the same file again)
  shares it. One whose `julia` names another installation, or whose
  `project` or `library` differs from what Julia started with, is refused
  as it is added, or, when Julia has not started yet, as its first library
  opens (`GUATIAO_ERR_BAD_VALUE`, naming the key and both values). Its
  `load_path` is added to `LOAD_PATH`. A source naming no `julia` takes
  the one running.
- **Julia already running in the process** (the host is Julia, or another
  copy of this file started it) is not joined: the source is refused as it
  is added, `GUATIAO_ERR_UNSUPPORTED`, saying a Julia host registers its
  packages itself with `Guatiao.register_library`.
- **A start that failed** answers every later source and open with its
  first words (`GUATIAO_ERR_UNSUPPORTED`) and a note `julia`: what it left
  behind cannot start again.
- **Every evaluation is caught in Julia** and answered as an error with
  Julia's message: an error Julia raised with no handler would end the
  process. What `jl_init` itself cannot survive (a damaged installation)
  ends it; the system image is looked for first so that a path holding no
  Julia is a refusal instead.

## A module is loaded once

Julia cannot unload or redefine a module. A package whose files changed
after it was loaded (its stamp moved, or its version) is refused when a
refresh opens it again: `` `JlGreeter` changed after this process loaded it
at 1.0.0, and Julia loads a module once: this process keeps the version
it loaded, and 1.1.0 needs a new process ``, with a note under the
package's id. The registry keeps serving the build it has (the old one
leaves only once a new one opens). It never answers the old library under
the new version.

## Costs

Measured with `tests/cases.rs` on Windows 11 ARM64 running x64 Julia
under emulation and on Linux aarch64 (WSL), on a machine running other
builds: orders of magnitude only.

| | Windows x64, emulated | Linux aarch64 |
| --- | --- | --- |
| first refresh, depot empty: Julia starts, precompiles and loads `Guatiao` and the package | 17.5 s (1.13 and 1.10) | 9.1 s (1.13), 7.2 s (1.10) |
| first refresh, caches warm | 5.7 to 7.4 s | 5 to 6 s |
| first call of a slot | 0.49 s (1.13), 9 ms (1.10) | 0.33 s (1.13), 3 ms (1.10) |
| later calls (`greet`) | 3.1 to 3.5 us | 2.1 to 2.7 us |
| 4 threads x 20 calls each running `GC.gc()`, the main thread asleep | 2.0 to 3.8 s | 1.3 to 2.7 s |

## Signals

`jl_init` installs Julia's signal handling for the whole process, which a
host expecting its own must know:

- **Linux**: measured from `/proc/self/status` before and after the first
  open, Julia installs handlers for `SIGINT`, `SIGILL`, `SIGABRT`,
  `SIGFPE`, `SIGUSR1`, `SIGUSR2`, `SIGSYS` and signal 33, and ignores
  `SIGTRAP`. It also takes `SIGSEGV` and `SIGBUS`, which its collector's
  safepoints and its stack overflow detection raise on purpose; the test
  process (a Rust program, with handlers of its own for those two) shows
  them as handled before and after. `SIGPIPE` was ignored already.
- **Windows**: Julia installs a vectored exception handler and a console
  control handler (Ctrl-C); not measured here.

A host that installs its own `SIGSEGV` handler after Julia starts breaks
Julia's collector. Not configurable: Julia without its handlers
(`--handle-signals=no`) is not safe with threads.

## Not possible

- A Julia library as a library file a scan maps: its slots are made at run
  time, outside any file's executable sections.
- Reloading a changed package, or a second Julia, in one process.
- Joining a Julia the host already runs: a Julia host registers its
  packages itself.
- Isolation between libraries: every package runs in the one Julia, with
  the process's rights.

## Gotchas

- **The first open is slow**: Julia starts, then precompiles `Guatiao` and
  the package into the first depot (`JULIA_DEPOT_PATH`, else `~/.julia`)
  the first time; later processes load the caches.
- **The first call of each slot compiles it.**
- **`load_path` is how Julia finds `Guatiao`** and the kind packages,
  unless the active `project` names them.
- **A host must call no provider while it is unloading this file**: it is
  never unloaded while Julia runs, as the descriptors live in Julia.
