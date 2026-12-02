# guatiao-source-py

[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guatiao/blob/main/LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/Boriken-Dev/guatiao/test.yaml)](https://github.com/Boriken-Dev/guatiao/actions/workflows/test.yaml)

A [guatiao](https://crates.io/crates/guatiao) **source of libraries
written in Python**: any guatiao host, in Rust, C, Python or Dart, adds
this one file and calls providers written in Python as it calls the ones
written in Rust or C.

> **Status: alpha, not published.** Built from this repository against
> the Python it will run with.

## Features

- **One module, two ways in.** A Python library is a module written with
  the Python binding's `guatiao.provide`: a Python host registers it
  directly, and this bridge serves the same module to a host in any
  language.
- **Libraries come and go while the host runs.** The host calls
  `refresh()`: a new manifest is opened, an edited module is imported
  afresh while instances of the old build still answer, a deleted
  manifest retires its library. Nothing runs on its own: no thread, no
  watcher.
- **Checked before served.** Listing reads manifests and imports nothing;
  opening refuses a module whose name, version or kinds differ from its
  manifest, or whose top-level package is already imported from
  elsewhere, and says which.
- **One interpreter for the program**, started when the source is added,
  or the host's own when the host is Python, and never finalised.

## Building

```bash
PYO3_PYTHON=python3 cargo build --release --manifest-path crates/guatiao-source-py/Cargo.toml
```

The output is `libguatiao_source_py.so`, `libguatiao_source_py.dylib` or
`guatiao_source_py.dll`. It builds for CPython's stable ABI from 3.9, which
decides where one build runs:

| OS | the build links | so one build serves |
| --- | --- | --- |
| Windows | `python3.dll`, nothing versioned | every CPython from 3.9 on, found on the DLL search path |
| Linux | `libpython3.X.so` of the Python it was built with | that minor version |
| macOS | that Python's framework or `libpython3.X.dylib` | that minor version |

On Windows a host that is not Python names the directory holding
`python3.dll` (`sys.base_prefix`) in the configuration's `import_dirs`,
which the registry takes for itself; or it puts that directory on `PATH`
and sets its registry's import search to `path`. The registry maps
`python3.dll` before the bridge reads its configuration, so `home` alone
does not bring it; the installation in `import_dirs` is the interpreter's
`home` as well unless another is named.

The interpreter it starts takes nothing from the environment unless told
to: `isolation` is `shipped` (the default: a `._pth` or `pyvenv.cfg`
shipped beside the host's executable, and the configuration's `home`),
`inherit` (`PYTHONPATH`, `PYTHONHOME` and user site-packages as well, as
a `python` started there would) or `isolated` (only `home` and `paths`).
A Python host's own interpreter is used as it is. When the environment
reaches the interpreter, or a `home` is not applied, the first refresh
tells the host so in its `notes`.

## Quick start

A manifest beside each library, `py_greeter.guatiao`:

```toml
type = "python"                     # the source that serves it
module = "py_greeter"               # the library: its id, imported by this name
kinds = ["greeter", "counter"]      # checked against what the module serves
paths = ["."]                       # put on sys.path, relative to this file
```

and a host adds the bridge with where the manifests are:

```rust,ignore
let mut config = Map::new();
config.set("dirs", List::from_iter(["/opt/myapp/python"]));
let source = registry.add_source_file(Path::new("/opt/myapp/libguatiao_source_py.so"), &config)?;
let changed = registry.refresh();     // what loaded, retired or was refused
```

From C it is `guatiao_registry_add_source_file` and
`guatiao_registry_refresh`; from Python `Registry.add_source_file` and
`refresh`. [`examples/python_provider`](https://github.com/Boriken-Dev/guatiao/tree/main/examples/python_provider)
holds two libraries and the commands that serve them to the example hosts.

## What Python cannot do here

- **Keep modules apart.** Every library imports into one interpreter: two
  libraries needing different versions of one package need separate
  processes.
- **Confine a library.** A host scope (`Registry::scope_source`) limits
  which providers a library is handed, but any Python library can reach
  another library's host and the process itself, so the scope is advisory
  here. Run an untrusted library out of process, through
  `guatiao-source-remote`.
- **Reload a compiled extension.** Closing drops a library's modules, so a
  refresh imports edited `.py` files afresh; an extension module (`.so`,
  `.pyd`) stays loaded until the process exits.
- **Run calls in parallel.** Every call into Python takes the GIL.
- **Run a kind's default body.** A method the class leaves out is a null
  slot, for which a Rust caller runs the kind's default; a caller written
  in Python has no default to run and raises `Unsupported`.

## API overview

| Item | What it is |
| --- | --- |
| `guatiao_source` | the entry point a host's `add_source_file` calls; answers a `guatiao_source_info` |
| configuration | `{"dirs": [..], "manifests": [..], "paths": [..], "isolation": "shipped", "home": ".."}`, and the registry's `import_dirs` |
| `*.guatiao` | one Python library: `type = "python"`, `module`, `kinds`, `paths`, optional `version` |
| `guatiao.host` | in a library: `providers(kind)`, `get(key)`, `bind(view, KindClass)`, the providers its host has loaded, limited to the kinds it scoped the source to |

[`AGENTS.md`](https://github.com/Boriken-Dev/guatiao/blob/main/crates/guatiao-source-py/AGENTS.md)
is the full reference.

## Development

```bash
cargo build --workspace --all-features                 # the guatiao library the tests' C host links
PYO3_PYTHON=python3 cargo build --manifest-path crates/guatiao-source-py/Cargo.toml
GUATIAO_LIBRARY=target/debug cargo test --manifest-path crates/guatiao-source-py/Cargo.toml
```

The crate is a workspace of its own, so no other build in the repository
needs a Python to link against. Its tests add the bridge from a Rust host
and a C host, and start it under each `isolation` in a process of its own
with files and variables planted (`tests/isolation.rs`, using the Python
whose `python3.dll` is first on `PATH` on Windows, `PYO3_PYTHON` or
`python3` elsewhere); the Python suite (`bindings/python/guatiao/tests/test_bridge.py`)
adds it from Python and edits a library under a refresh.

## License

MPL 2.0 — see [LICENSE](https://github.com/Boriken-Dev/guatiao/blob/main/LICENSE).
