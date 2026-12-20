# guatiao-source-py — shipped API header

A guatiao source serving libraries written in Python. A `cdylib` and
nothing else: no Rust API, nothing links it. A host adds the file with
`add_source_file` and calls `refresh()`; the libraries it serves are
Python modules written with the Python binding's `guatiao.provide`
(`bindings/python/guatiao/src/guatiao/AGENTS.md`, "Providers written in Python").

Depends on `guatiao`, `guatiao-bridge` (manifests, stamps, refresh and
the source table; CPython is its engine, `ThreadModel::Locked`, building
its own kind tables) and `pyo3` 0.30 with `abi3-py39`. Not published
(`publish = false`); a workspace of its own, so no other build needs a
Python to link against.

## The C surface

```c
guatiao_status guatiao_source(const guatiao_host_info *host,
                              const guatiao_value *config,      /* a map, or null */
                              const guatiao_source_info **out,  /* kept for the process */
                              guatiao_provider_error *err);
```

As `guatiao.h` declares the entry point of any source file. The file
declares `source=python`, so `scan_dir` reports it as `Skipped::Source`
and never maps it as a library. The answered table is leaked for the
process, as is the interpreter; adding the file twice adds two sources
over the one interpreter.

## Configuration

The file declares its settings as `guatiao_source_settings`
(`include/python.settings.json`, the schema of `BridgeSettings<PySettings>`),
which a host reads before it maps the file, so the table below is rendered
from the schema (`Registry::source_file_settings`) and a configuration that
does not fit, a key it does not declare included, is `GUATIAO_ERR_BAD_VALUE`
and starts no interpreter. The interpreter imports and runs what it finds
under `dirs`, `manifests`, `paths` and `home`, and takes its environment
under `isolation` `inherit`. The registry tells a host that gives a setting
at other than its default with a note on the first refresh:
`<path> = <value> (default: <default>)`.

| key | holds | default |
| --- | --- | --- |
| `dirs` | directories whose `*.guatiao` files of type `python`, and those of their immediate subdirectories, are libraries | none |
| `manifests` | manifest files, listed as well | none |
| `paths` | put first on `sys.path` once, when the source is added: where `guatiao` and shared kind modules are | none |
| `isolation` | how much the interpreter this file starts takes from outside the configuration: `shipped`, `inherit` or `isolated` (below) | `shipped` |
| `home` | the Python installation that interpreter runs from (`sys.base_prefix`): an existing directory, relative to this file's; not taken under `inherit`. It does not decide where `python3.dll` comes from: that is mapped before this file runs (`import_dirs`) | CPython's own answer; under `isolated`, libpython's directory (Windows) or the one above its `lib` |
| `import_dirs` | the registry's, not this file's: on Windows, where `python3.dll` (and the `python3XX.dll` it forwards to) is found when it is not beside the file or the host, as `[sys.base_prefix]`; on Linux and FreeBSD, where `libpython3.X.so.1.0` is found when the dynamic loader does not find it (the Python's `lib` directory); relative to this file's directory | none |

`home` under `inherit` or naming no directory is `GUATIAO_ERR_BAD_VALUE`
(the one rule between fields, checked when the interpreter starts); a
configuration that is not a map,
`GUATIAO_ERR_WRONG_KIND`; an interpreter that cannot start,
`GUATIAO_ERR_UNSUPPORTED`.

## Isolation

The interpreter is started from CPython's isolated configuration unless
`isolation` is `inherit`, so a host's environment does not choose the
code a library runs:

| `isolation` | `sys.path` and `site` read | ignored |
| --- | --- | --- |
| `shipped` (the default) | what is shipped with the program: a `._pth` or a `pyvenv.cfg` beside the host's executable, and on Windows the executable's own directory, which CPython puts on `sys.path` (a module or `sitecustomize.py` there is found); `home`; the installation's site-packages | `PYTHONPATH`, `PYTHONHOME` and every other `PYTHON*` variable, user site-packages, a program found on `PATH` |
| `inherit` | the environment as well, as a `python` started there would | nothing |
| `isolated` | exactly the standard library of `home` (else of libpython's own installation) and `paths`: the module search path is set to it, `site` is not run, and from 3.14 CPython is told the executable is the installation's own | everything beside the host's executable, the installation's site-packages, the environment |

A configuration that sets `inherit` is told by the first refresh's note of
the setting, before the source runs. What only the source knows it tells as the
refresh's notes (every binding's `refresh` hands them over;
`docs/encodings.md`, "A source's note"), the first refresh after it was
added:

| subject | when | detail |
| --- | --- | --- |
| `isolation` | this file joined an interpreter whose `sys.flags.ignore_environment` is 0 | `{"effective": "inherit", "configured": "<the configuration's isolation, shipped when unnamed>", "joined": true}` |
| `home` | `home` was named and the interpreter was joined, so it is not applied | `{"home": "<as named, made absolute>"}` |

The import search and `import_dirs` are the registry's, set by the host
in its own call: no note tells them back.

`home` and `isolation` apply when this file starts the interpreter: the
first source added decides, and a later one asking for another
`isolation` or `home` is refused (`GUATIAO_ERR_BAD_VALUE`, naming both).
A relative `home` is this file's directory's. A start that failed leaves
CPython where it cannot start again: every later source is refused with
the first failure's words (`GUATIAO_ERR_UNSUPPORTED`). An interpreter
already running in the process (the host is Python, or another copy of
this file started it) is used as it is: `isolated` is refused unless its
`sys.flags.isolated` is set, and `shipped` named in the configuration
unless `sys.flags.ignore_environment` is (`GUATIAO_ERR_BAD_VALUE`); the
default and `inherit` join it, and `home` is not applied.

What CPython reads whatever it is told is refused rather than read
(`GUATIAO_ERR_UNSUPPORTED`, naming it): before 3.14 on Windows `site`
reads a `pyvenv.cfg` beside the executable or one directory up, so
`isolated` refuses while one is there; on macOS `site` takes `sys.prefix`
from `__PYVENV_LAUNCHER__`, so `shipped` and `isolated` refuse while it
is set (by reading CPython's `site`, not run on macOS). A Python older
than 3.9 is refused. 3.9 and 3.10 on Windows find no standard library
with no `home`, from either configuration, so `shipped` and `inherit` (with
no `PYTHONHOME`) give them libpython's directory. From 3.14 every mode is
started through `PyInitConfig` and a failure is a refusal; before, `inherit`
is `Py_InitializeEx(0)`, which ends the process where CPython cannot
start. Elsewhere than Windows `inherit` names the program `python3` and
CPython looks it up on `PATH`, so a virtual environment whose `bin` is
there decides `sys.prefix`; `shipped` and `isolated` name the program
themselves. Measured on Windows with 3.9, 3.11 and 3.14 and on Linux with
3.14 (`tests/isolation.rs`).

The binding inside loads the guatiao functions this file exports, unless
`GUATIAO_LIBRARY` is set or the host is Python and its binding already
loaded a library: one copy of the C surface either way.

## A manifest

```toml
module = "pkg.greeters"             # required: imported by this name; the library's id
kinds = ["greeter", "counter"]      # required: exactly the kinds its providers serve
paths = ["."]                       # put on sys.path while open, relative to this file
version = "1.0.0"                   # optional
```

Without `version`, the module's source is found on `paths` (without
importing it) and its `__version__` read as a string literal with `ast`;
anything else is a refusal asking for `version` in the manifest.

## What each slot does

- **`list`**: every manifest, in path order, each once. A candidate's id
  is its `module`, its stamp the manifest's content with the newest
  modification time of a `.py` file under its `paths` (`__pycache__`
  skipped; at most 10 000 files, 8 levels). Imports nothing. A manifest
  that does not parse is listed under its path, so opening it reports
  why.
- **`open`**: takes the GIL, puts the manifest's `paths` on `sys.path`,
  drops any module already imported from under them, imports `module`
  afresh, builds its library with `guatiao.provide.library_of`, and
  answers its descriptor. Refused (`GUATIAO_ERR_BAD_VALUE`, the reason
  in `err`): a module whose version or kinds differ from the manifest; a
  module whose top-level package is already imported from elsewhere
  (both paths named); any exception the import raises, as
  `TypeName: message`. An id no longer listed is `GUATIAO_ERR_NOT_FOUND`.
  The host that is opening the library is told to the engine first
  (`Engine::host`), and the library's code reaches it through
  `guatiao.host` (below).
- **`close`**: lets the library's own instances go (`Library.close`),
  drops from `sys.modules` exactly the modules that open imported (never
  a newer build's), and takes its paths off `sys.path` once no open
  library uses them. The registry calls it when nothing holds the
  library, so an old build stays open for an instance built from it.

## Asking the host

The library's code can ask the host that loaded it for the providers the
host has loaded, with the Python binding's `guatiao.host`:

```python
from guatiao import host
from greeter_kind import Greeter

def greet(self, name):
    for view in host.providers(Greeter):     # every provider of the kind, unavailable ones too
        if view.available():
            return host.bind(view, Greeter).greet(name)
    host.get("acme_hello")                   # one by key; guatiao.NotFound when none
```

`providers(kind)` is an empty list when no provider serves the kind.
A host that scoped the source (`Registry::scope_source`) gives its
libraries a host that sees only the providers whose kinds it named: the
others are as absent (`providers` leaves them out, `get` raises
`guatiao.NotFound`).

**That scope is advisory, not a security boundary.** Every library runs in
the one interpreter of the process, so a library can reach another
library's host (through `sys.modules` or the interpreter's objects) and
the process itself (`ctypes`, `os`). The scope keeps well-behaved code to
the providers it was meant to use. To isolate an untrusted Python library,
run it out of process: serve it from a peer through
`guatiao-source-remote` (its libraries are not handed this registry's host
at all, so `scope_source` does nothing for them; the peer's own registry
decides what they see).

Each open gets the host that opened it (a source with libraries in two
registries answers each its own), and a call is answered by the host of the
module whose code is running, found from the calling frame; from code that
no host loaded as a library it raises `RuntimeError`. A view holds the
host's pin on its provider's library, and so does a table bound from it,
until the Python object is dropped.

**A lookup while the module is imported (the library's `describe`) sees only
the libraries registered before this one.** Look a peer up from a slot, on
every call.

## Modules, read through the host

While a library is open, a finder first on `sys.meta_path` serves every
module found under that library's own `paths` from the bytes the host's
`read_file` answers (`Host::read_file`): source compiled from those bytes,
a sourceless `.pyc` unmarshalled from them (its magic must be this
Python's). The file is not opened again and no `.pyc` is written for it.
A module is the library's by the `paths` entry it was found through, not
where it resolves, so a link there to a file elsewhere is the library's
too. Under the host registry's verified loading each module is shown to
its check as a file (`Role::File`) before it runs, the bytes accepted are
the bytes executed, and a refused module is never executed: the library
stays unloaded and the refresh reports the check's words
(`GUATIAO_ERR_REFUSED`). A manifest with no `version` has its module's
source read at listing too (for the literal `__version__`), through the
host as well. With no check set the read is the host's plain read of the
file (no `.pyc` is written for a library's modules either way).

What Python runs by path and not from bytes, found under the library's
own `paths` (a compiled extension module, which the interpreter would take
before a `.py` of the same name; a module in a zip), is refused with an
`ImportError` naming it while the host checks the files it reads
(`Host::checks_files`, asked as each module is found); with no check set it
imports as ever. A module imported later, from a provider call, is read
and checked then, on that call's thread.

Not covered, because they are the interpreter's installation and not the
library's: the standard library, site-packages, and a directory named in
the source's `paths` (where `guatiao` and the kind modules live) unless it
is also under the library's own `paths`; nor anything the library's code
opens or runs itself (`open`, `exec`, `runpy`, `ctypes`, `importlib` by
hand). The check sees every module the library imports from its own
directories, and can refuse one it does not know.

`tests/reads_through_host.rs` keeps `src/` free of any other read of a
library's file.

## Where it runs

pyo3's embedding links one `libpython` at build:

- **Windows**: the DLL imports `python3.dll` and nothing versioned; one
  build serves every CPython from 3.9 on. A Python host has it loaded
  already; any other names the Python installation in the
  configuration's `import_dirs` (the registry maps `python3.dll` and the
  `python3XX.dll` it forwards to from there, under its default import
  search), or puts it on `PATH` and sets the registry's import search to
  `path`. The file imports `python3.dll` by name, so the registry maps it
  before any of this file's code runs: `home` cannot choose it, and a
  configuration naming only `home` is refused under the default search.
  The installation named in `import_dirs` is the interpreter's `home`
  too when `home` is not given; name `home` as well only for a standard
  library kept elsewhere, of the same version (another version's is
  refused, in CPython's words).
- **Linux**: the build has `NEEDED libpython3.X.so.1.0`, the minor of the
  Python it was built with (`PYO3_PYTHON`), abi3 or not; build one per
  minor, against the host's own when the host is Python. A host that is
  not Python names that Python's `lib` directory in the configuration's
  `import_dirs`: the registry maps libpython from there, in the global
  scope, when the loader does not find it.
- **macOS**: links that Python's framework
  (`/Library/Frameworks/Python.framework/Versions/3.X/Python`) or
  `libpython3.X.dylib` likewise; one build per minor.

A host that is not Python must find that library: a system Python's is
where the loader looks; another (pyenv, a CI toolchain cache) needs its
`lib` directory in the configuration's `import_dirs` (Linux) or on
`LD_LIBRARY_PATH` (Linux) or `DYLD_FALLBACK_LIBRARY_PATH` (macOS).

On Linux and macOS a host maps the bridge, and libpython with it,
`RTLD_LOCAL`, where an extension module (`_ctypes`, any compiled package)
cannot find the interpreter's symbols. `guatiao_source` reopens the
libpython already mapped with `RTLD_GLOBAL | RTLD_NOLOAD` before starting
the interpreter; a Python host's own symbols still come first.

A host that runs its calls on a stack it maps itself (Node's koffi) leaves
CPython 3.14 judging that stack too deep, so nothing a call drops is
freed. On Linux and macOS, before each call into Python, `src/stack.rs`
finds the mapping the call runs on (`/proc/self/maps`, `mach_vm_region`)
and hands it to `PyUnstable_ThreadState_SetStackProtection`, looked up by
symbol so older Pythons are untouched. Windows needs nothing.

## Gotchas

- **One interpreter, one trust level.** A scope given by
  `Registry::scope_source` is advisory for in-process Python libraries
  (see the host section above); isolation needs a separate process.
- **One interpreter, shared modules.** Every library imports into the
  same `sys.modules`: two libraries needing different versions of one
  package need separate processes. A compiled extension module stays
  loaded after close; only `.py` code is imported afresh.
- **The interpreter is never finalised**: CPython cannot be initialised
  again reliably, so the source is added once and kept.
- **`paths` is how a non-Python host finds `guatiao`** and the kind
  modules, unless they are installed in the interpreter's own
  `site-packages`; a virtual environment's packages are not seen by an
  embedded interpreter unless its `site-packages` is on `paths`.
- **Every call into Python takes the GIL**; calls are serialised by it, but a
  call that waits on its host (a listener, a handle's slot) has let the GIL go,
  since the guatiao binding calls through ctypes: another call answers
  meanwhile, and `tests/waiting.rs` holds it.
