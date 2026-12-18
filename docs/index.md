# guatiao

**One contract for passing configuration and providers between languages.**
A value model whose C form is plain structs, a JSON Schema through which a
provider says what it needs to be initialised, and an envelope through which
one shared library offers any number of providers. Nothing is opaque: a C,
C++, Dart, Fortran, Go, Julia, MATLAB, Node, Octave, Python, R or Rust consumer reads a tree, a schema or a descriptor
without calling into any library.

*Guatiao* is the Taíno pact in which two people exchange names and become
kin. An ABI is the same agreement between two sides of a boundary.

## Installation

The crates are on crates.io. A pre-release is only selected when it is named
exactly, so the version is spelled out:

```toml
[dependencies]
guatiao = "=0.0.0-alpha.1"
```

Every dependency sits behind a default-off feature, so a default build
pulls in nothing.

| Feature | Adds |
| --- | --- |
| `derive` | `#[derive(ToValue, FromValue, Schema)]` |
| `provider` | `#[guatiao::kind]`, `#[derive(Provider)]`, `guatiao::providers!` |
| `load` | `Registry::load_file`, `scan_dir`: mapping a library and calling it |
| `static-dlopen` | part of `load`: a statically linked Linux host loads through the system's own `ld.so` (`loader` is `load` without it) |
| `regex` | enforcing a schema's `pattern` when validating |
| `c-header` | regenerating the committed `include/guatiao.h` |

JSON, TOML and YAML, and forms, are a package of their own beside each
core one, over the `guatiao_serde` and `guatiao_intake` libraries: PyPI
`guatiao-serde` and `guatiao-intake`, pub.dev `guatiao_serde` and
`guatiao_intake`, npm `guatiao-serde` and `guatiao-intake`, the Go modules
`.../bindings/go/guatiao-serde` and `.../bindings/go/guatiao-intake`, the Julia packages
`GuatiaoSerde` and `GuatiaoIntake` (`bindings/julia/GuatiaoSerde`,
`bindings/julia/GuatiaoIntake`), the R packages `guatiao.serde` and
`guatiao.intake` (`bindings/r/guatiao.serde`, `bindings/r/guatiao.intake`), and in MATLAB,
Octave and Fortran the sub-packages `guatiao.serde` and `guatiao.intake` and
the modules `guatiao_serde` and `guatiao_intake` of the one package, and in
C++ the CMake packages `guatiao-serde` and `guatiao-intake`
(`bindings/cpp/guatiao-serde`, `bindings/cpp/guatiao-intake`). Each
finds its library through `GUATIAO_SERDE_LIBRARY` or
`GUATIAO_INTAKE_LIBRARY`, then `GUATIAO_LIBRARY` (a directory, or a file
exporting its functions, else the file beside it).

A Python consumer installs the bindings and points them at a library that
exports the ABI:

```bash
pip install guatiao
export GUATIAO_LIBRARY=/path/to/the/library
```

A Dart or Flutter consumer adds the package, whose build hook builds the
library from source for the target being built (see
[Dart and Flutter](flutter.md)), or points it at the same library:

```bash
flutter pub add guatiao
export GUATIAO_LIBRARY=/path/to/the/library   # or this, without the hook
```

In a browser the same package loads the WebAssembly module instead
(`await loadModule(url)`, see [In a browser](wasm.md)), with the same API.

A Node consumer, TypeScript or JavaScript, installs the package the same
way:

```bash
npm install guatiao
export GUATIAO_LIBRARY=/path/to/the/library
```

A Go consumer adds the module, built with cgo, and points it at the same
library:

```bash
go get github.com/Boriken-Dev/guatiao/bindings/go/guatiao
export GUATIAO_LIBRARY=/path/to/the/library
```

A Julia consumer adds the package from its directory of the repository
and points it at the same library:

```bash
julia -e 'using Pkg; Pkg.add(url = "https://github.com/Boriken-Dev/guatiao", subdir = "bindings/julia/Guatiao")'
export GUATIAO_LIBRARY=/path/to/the/library
```

An R consumer installs the source package from its directory of the
repository (it compiles a small C glue, which needs libffi) and points it
at the same library:

```bash
Rscript -e 'remotes::install_github("Boriken-Dev/guatiao", subdir = "bindings/r/guatiao")'
export GUATIAO_LIBRARY=/path/to/the/library
```

A GNU Octave consumer installs the package from a release (it compiles a
small MEX file, which needs libffi); a MATLAB consumer installs the
toolbox and runs `guatiao.build()` once. Both point it at the same
library:

```matlab
pkg install guatiao-VERSION.tar.gz; pkg load guatiao   % Octave
setenv('GUATIAO_LIBRARY', '/path/to/the/library')
```

A Fortran consumer adds the package with fpm (a git dependency on the
repository, whose root manifest builds `bindings/fortran/guatiao`) or CMake, and
points it at the same library:

```toml
[dependencies]
guatiao = { git = "https://github.com/Boriken-Dev/guatiao", tag = "..." }
```

A C++ consumer adds the CMake package (`find_package(guatiao CONFIG)`
with `guatiao_DIR` naming `bindings/cpp/guatiao`, or `FetchContent`) and
links the library it finds: the one `GUATIAO_LIBRARY` names, or one it
builds with cargo from the repository's sources:

```cmake
find_package(guatiao CONFIG REQUIRED)
target_link_libraries(app PRIVATE guatiao::guatiao)
```

A C consumer includes `guatiao.h` and links nothing to read a value.

## 30-second tour

Build a value in Rust, and read it back by converting rather than by a
getter per kind:

```rust
use guatiao::Map;

let mut map = Map::new();
map.set("host", "10.0.0.1");
map.set("port", 5900);

let host: &str = map.required("host")?.try_into()?;
let port: u16 = map.required("port")?.try_into()?;
```

The same tree from Python, over ctypes:

```python
from guatiao import Value

with Value(host="10.0.0.1", port=5900) as v:
    v.as_map()["port"].to_python()     # 5900
```

Load the plugins in a directory (the `load` feature) and call one through the
table its kind declares:

```rust
use guatiao::library::{Registry, scan_dir};
use std::path::Path;

let mut registry = Registry::new("my-host", "1.0");
scan_dir(&mut registry, Path::new("/opt/myapp/plugins"))?;
let greeter = registry.best("greeter").expect("something serves it");
```

## Where a library's imports are found

A library file the registry opens (loaded, scanned, watched, or added as
a source) is opened by the path the host named. What that file imports in
turn, such as `guatiao.dll` for a plugin written in C++ or a runtime it
ships beside itself, is found where the platform's loader looks:

| | where a file's imports are found |
| --- | --- |
| Windows, the default (`library`) | beside the file, beside the host's executable, in the system directory and in directories the process added (`AddDllDirectory`, Python's `os.add_dll_directory`); never the current directory or `PATH` |
| Windows, `path` | the same first; a library the file imports itself that they leave missing is then looked for in a source file's `import_dirs`, the Windows directory, the current directory and `PATH`, and mapped from there; everything else it imports is found as under `library` |
| Linux, FreeBSD | `LD_LIBRARY_PATH`, the directories the file's own `RUNPATH` names (`$ORIGIN` is the file's directory) and the system's; not the file's directory unless its `RUNPATH` names it, and not the current directory; then, for a source file, what its `import_dirs` hold of a needed library none of these finds |
| macOS | an import named `@rpath/...` on `DYLD_LIBRARY_PATH` and in the file's run paths (`@loader_path` is the file's directory), then the system's; not the file's directory unless a run path names it, and not the current directory |

A library the process has already loaded answers an import of its name
wherever it came from, so a host that loaded `guatiao.dll` itself serves
every plugin that imports it. A plugin that ships its imports beside it
loads under the default on Windows as it is, on Linux and FreeBSD built
with `-Wl,-rpath,'$ORIGIN'`, and on macOS when what it imports is named
`@rpath/...` and it is built with `-Wl,-rpath,@loader_path`. A host that verified a plugin file keeps, on
Windows, the plugin's imports to its directory, the host's and the
system's.

A source file whose imports live in a directory of their own, such as
the Python bridge, which imports `python3.dll` from a Python installation
(or `libpython` on Linux and FreeBSD), names it in its configuration's
`import_dirs`, which the registry takes for itself: on Linux and FreeBSD a
bare `DT_NEEDED` name of the file that no loaded library answers to and
the dynamic loader does not find is mapped by its full path from the first
directory holding it (in the global scope, so a Python extension module
finds the interpreter's symbols), with what it needs and is missing in
turn; on Windows a library the file imports itself and the search
leaves missing is mapped from the first of them holding it, with what it
forwards to beside it (`python3XX.dll`), under either setting; a relative
one is the file's directory's. A library mapped that way, or from `PATH`
under `path`, is the process's while the file that needed it is: any
library loaded meanwhile that imports the same name binds to it.
`path` is the host's choice for a file whose imports are wherever `PATH`
says: `Registry::set_import_search(ImportSearch::Path)`, in C
`guatiao_registry_set_import_search(reg, GUATIAO_IMPORT_SEARCH_PATH)`,
and the same setting in every binding's registry. It widens only what the
file itself imports and the default leaves missing. Other platforms have
no such choice per file and ignore both: there the file's own `RUNPATH`
and the loader's environment decide.

## What a source file accepts

A source file declares its settings as a JSON Schema
(`guatiao_source_settings`), and a host reads it before it maps the file:
`Registry::source_file_settings(path)`, in C
`guatiao_registry_source_file_settings`, and in the bindings' registries (`source_file_settings`). The answer is that schema plus
the registry's own `import_dirs`. `add_source_file` checks its
configuration against the schema before it maps the file, so a
configuration that does not fit, an unknown key included, is refused
(`GUATIAO_ERR_BAD_VALUE`) and none of the file's code has run; a file that
declares no settings is refused. A setting the configuration gives at
other than its schema default is told as a note with the source's first
refresh (`<path> = <value> (default: <default>)`), and
`guatiao_schema_differences` lists them for a host that decides for
itself. [Encodings](encodings.md) states the symbol and the notes.

## Checking a library before it runs

Mapping a library runs its initialisers, so a host that pins its plugins
(by digest, by a publisher's signature) has to check a file's bytes before
the loader sees it, and has to be sure the loader maps those same bytes and
not a file swapped in after the check. A registry does that when the host
gives it a check: `Registry::set_verify(Some(Verify::new(Placement::Held,
check)))`, in C `guatiao_registry_set_verify` with a `guatiao_verify`.
From then on every file it opens (loaded, scanned, watched, or added as a
source) is read once, hashed with SHA-256 and shown to the check with its
path, its bytes, the digest and whether it is a library, a source file or
an import; only if the check accepts are those bytes mapped. A refusal maps nothing,
so none of the file's code runs, and is reported with the digest.

| | `Placement::Held`: the file itself, held until it is mapped | `Placement::Copy(dir)`: a copy kept in `dir` |
| --- | --- | --- |
| Windows | the file is opened so that no one can write, delete or rename it, or a directory above it, read through that handle, and mapped by the path the handle names; the handle is kept until the library is unloaded | the copy is held and mapped the same way |
| Linux | the bytes are written into an anonymous file sealed against every change and mapped through `/proc/self/fd`; the file on disk is never opened again, and the bytes stay in memory while the library is loaded | the copy is mapped through `/proc/self/fd` from the descriptor it was read back through |
| macOS, FreeBSD | not offered: the setting is refused | the copy is mapped by its path |

A copy is kept at `<dir>/<hex>/<name>`, named by the SHA-256 of its bytes
and the file's own name, so a later load of the same bytes, in this
process or another, after a restart, maps it without writing it, and a
copy whose bytes do not match its name is replaced. Nothing removes a
copy but the host: `guatiao::library::verified::copies(dir)` lists them
and `remove_copies(dir, keep)` removes those `keep` lets go, reporting
any a process still holds, and `remove_unfinished(dir, older_than)` the
half-written files a writer that died left behind (in C
`guatiao_verified_copies`, `guatiao_verified_remove` and
`guatiao_verified_remove_unfinished`); none of them follows a link or a
junction. `dir` must be a directory only the host's own account can
change: on unix owned by its user, writable by no one else, under
directories owned by root or that user that no one else can write unless
sticky (as `/tmp`); on Windows owned by its account (or SYSTEM or the
Administrators), its access list letting no other account add or remove
anything, and no junction. A directory the registry makes for copies is
made for the host's account alone (on Windows with an access list that
inherits nothing), so naming a fresh directory is enough; an existing one
is judged as it is. A digest directory that is a link or a junction
is always refused. On Windows the copy's directory is where the loader
looks first for the copy's imports, which is why no one else may write it.
A library that finds its imports beside itself does not find them beside a
copy.

On Windows, a library the file imports that the registry maps first,
because the search left it missing (from a source file's `import_dirs`, or
from `PATH` under the import search `path`, with what it forwards to beside
it), is checked as well, as an import (`Role::Import`, in C
`GUATIAO_ROLE_IMPORT`), with the path it was found at; so is each file in
the library's own directory that the loader would take for one of its
imports, for an import of that import, or for a library one forwards to. Each is held and
read and checked before the first of them is mapped, then mapped from where
it lies, never copied, so a refusal of one runs none of them and not the
file. A delay-loaded import counts as an import here: the loader's
delay-load helper never looks beside the library on its own, but takes the
file shown, still held, if the library adds that directory to the search.
What the loader finds elsewhere (beside the host, in a directory the
process added, in the system directory, a library already loaded) is not
shown to the check: a host pinning those keeps them where only it can
write.

On Linux and FreeBSD a checked library is mapped from a descriptor or a
copy, so a `$ORIGIN` in its run path names no real directory. Each file its
`DT_NEEDED` entries name that sits in a directory its `DT_RUNPATH` (or
`DT_RPATH`) gives as `$ORIGIN` or `${ORIGIN}`, taken against the
directory of the file the host named, is shown to the check as an import
(`Role::Import`), as is each such file's own needed file from its own
directory, unless a library already loaded answers to the name. Every one is
checked before the first is mapped; each is then mapped from the bytes the
check saw, before the library, which binds to them by `DT_SONAME` (a needed
file with none is not bound, and the load fails). This holds under either
placement. A refusal runs none of them and not the library, and the
reason names the file. The same holds for the files a source file's
`import_dirs` supply for a needed name nothing else answers (they are
mapped in the global scope). On macOS each import the file names
`@loader_path/...`, or `@rpath/...` with an `LC_RPATH` of `@loader_path` or
below it, that is a file beside the original (below its directory, `..`
never followed) is shown the same way, as are the imports of those files,
and mapped before the copy: dyld expands `@loader_path` to the copy's
directory, so each import is written at the place the same name expands to
there, opened, and removed again, and dyld answers the copy's load from the
image already loaded at that path, whatever install name the import holds.
An `@rpath/...` name that a library already loaded in the process answers
by its install name is not followed, as on Linux. `@executable_path`,
absolute names, `DYLD_LIBRARY_PATH` and the system's libraries are left to
dyld, and a source file's `import_dirs` are not read.

A source reads its libraries' own files (manifests, scripts, the modules
they import, wasm bytes, the kind documents it is configured with)
through the host it was given (`Host::read_file`, the `read_file` slot of
`guatiao_host_services`), so each is shown to the check too, as a file
(`Role::File`, in C `GUATIAO_ROLE_FILE`), and the bytes the check
accepted are the ones the source interprets, never the path opened again.
A refused file is `GUATIAO_ERR_REFUSED` with the check's words, which the
next refresh reports for that library. The Rhai, JavaScript, Lua and
WebAssembly sources do this for every file of a library they read
themselves: its manifest, its script and the modules their own `import`
or `require` finds. The Python source serves a library's modules from the
bytes it read, and refuses, while the host checks, a compiled extension
module or a zip under the library's own paths, which Python could only
run by path.

**Threads.** A library, a scan or a source file is checked on the thread
calling the registry. A source's own files are checked on the thread the
source reads them on: a script engine's own thread (JavaScript, Lua,
Rhai), or, for a Python module imported lazily, whichever thread calls
the provider. Two checks may run at once, and the check's state may be
let go after `set_verify` or the registry's end has returned, on the
thread of the last read. A check that can run only on the host's thread
(a callback into Dart, Node, R, MATLAB, Octave or Lua) is bound to it
(`Verify::on_this_thread()`, `GUATIAO_VERIFY_SAME_THREAD`): a file read on
another thread is refused with words saying so, and that library does not
load. Those bindings bind theirs, so a JavaScript, Lua or Rhai library
cannot be loaded under their check. A check that calls its own registry
is answered `GUATIAO_ERR_BUSY`.

Every check is on by default. A file that cannot be held (on Windows, one another
handle has open for writing) is refused unless the host allows `unheld`, and
a scanned file whose bytes declare something other than what its probe
showed is refused unless it allows `changed-declaration`; a copy directory
another account can write is refused unless it allows `shared-copy-dir`,
and a copy on Linux with no `/proc` unless it allows `copy-by-path` (on
macOS and FreeBSD a copy is always mapped by its path, and says so); a
library that loaded under an allowance reports it. A host that sets no check pays nothing:
nothing is read or hashed beyond what loading always does. On Linux a
library mapped this way is named `/proc/self/fd/N` in debuggers and
backtraces, and one that finds its imports beside itself (`RUNPATH
$ORIGIN`) does not find them there.

### What the check does not cover

It keeps another account, or a writer racing the load, from changing the
bytes between the check and their use. It does not cover:

- the host's own account, administrators, root or a debugger: on Linux and
  macOS the host's own account can rewrite a copy after it is mapped;
- imports the platform's loader finds by itself: on macOS what is not named
  `@loader_path/...` or `@rpath/...` (`@executable_path`, an absolute name,
  `DYLD_LIBRARY_PATH`, the system's libraries); on Linux and FreeBSD what it finds through `LD_LIBRARY_PATH`, an
  absolute `RUNPATH`, the loader's cache, the system directories or an
  object already loaded (libpython among them, unless a source file's
  `import_dirs` supply it), and anything a needed
  file's name with a `/` names; on Windows
  what it finds beside the host, in a directory the process added, in the
  system directory or already loaded, what an import mapped from
  `import_dirs` or `PATH` imports itself, what a delay-loaded import finds at its first call elsewhere than beside the library (the standard search: the host's directory, the system's, the current directory, `PATH`), and any library a library loads itself as it runs (narrow the
  process's search with
  `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS)`);
- files a library's own code opens as data: Lua's `io.open`, Python's `open`, `exec`, `runpy`, `ctypes` and
  `importlib` used by hand, anything a native library reads (a Lua
  library's `dofile`, `loadfile` and `require` read through the host, and
  Lua has no `package.loadlib`, so code a Lua library loads from a file is
  checked);
- a held file on a file system that does not enforce Windows share modes
  (`\\wsl$`, a share whose own local writers ignore them);
- the path the check is shown, which is advice: only the bytes and their
  digest are bound to what runs, so pin by digest;
- another `/proc/self/fd/N` opened later in the process, which glibc may
  answer with a library mapped through that name;
- `guatiao-remote-server` and a remote source's peers, which load with no
  check.

## Learn more

- [Passing data](ownership.md): who owns a tree, which allocator it is in,
  and how to pass one across a call or a library without copying it.
- [Rust API reference](https://boriken-dev.github.io/guatiao/rust/guatiao/index.html), built by rustdoc
  from the crates in this workspace.
- [Python, host and provider](python.md): calling libraries from Python,
  and writing one in Python that a host in any language loads.
- [Node.js, host and provider](node.md): calling libraries from Node,
  and writing providers in TypeScript that a host in the same process
  calls.
- [Go, host and provider](go.md): calling libraries from Go, and writing
  providers in Go, linked into a host or built as a library file any host
  loads.
- [Julia, host and provider](julia.md): calling libraries from Julia, and
  writing providers in Julia that a host in the same process calls.
- [R, host and provider](r.md): calling libraries from R, and writing
  providers in R that a host in the same session calls on R's thread.
- [MATLAB and Octave, host and provider](matlab.md): calling libraries from
  MATLAB or GNU Octave, and writing providers as classes that a host in
  the same session calls on the interpreter's thread.
- [Fortran, host and provider](fortran.md): calling libraries from
  Fortran, and writing providers in Fortran, linked into a host or built
  as a library file any host loads.
- [C++, host and provider](cpp.md): calling libraries from C++, and
  writing providers as C++ classes, linked into a host or built as a
  library file any host loads.
- [Many providers from one source](language-bridges.md#many-providers-from-one-source):
  serving any number of libraries written in Python, JavaScript, Lua,
  Rhai or WebAssembly from one source file: manifest names and versions,
  what a refresh refuses, and the kinds a source is given.
- [One library for your application](app-library.md): guatiao's C
  surfaces in a library of the application's own, and every binding
  using it.
- [Python API reference](api/python.md), for the ctypes bindings.
- [Dart API reference](api/dart.md), for the Dart bindings, over `dart:ffi`
  or the WebAssembly module on the web -- a plain Dart package, so a
  Flutter app uses the same one.
- [Changelog](changelog.md).
