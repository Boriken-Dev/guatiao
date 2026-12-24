# guatiao-source-julia

[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guatiao/blob/main/LICENSE)

A [guatiao](https://crates.io/crates/guatiao) **source of libraries
written in Julia**: any guatiao host, in Rust, C, Python or any other
language, adds this one file and calls providers written in Julia as it
calls the ones written in Rust or C.

> **Status: alpha, not published.** Built from this repository.

## Features

- **One package, two ways in.** A Julia library is a package written with
  the Julia binding's `@provider`: a Julia host registers it with
  `Guatiao.register_library`, and this source serves the same package to a
  host in any language.
- **Nothing links Julia.** The file finds a Julia installation at run time
  (the configuration's `julia`, `JULIA_BINDIR`, or the `julia` on `PATH`)
  and starts it when the first library opens; listing starts nothing.
- **Calls from any thread.** Julia runs on a thread of its own between
  requests; a provider's slots are Julia functions the host calls
  directly, from any thread, several at once.
- **Refusals in words.** No Julia, a Julia built for another architecture,
  a package that does not load, a provider that throws: each is an error
  with Julia's or the source's words, never the end of the process.

## Building

```bash
cargo build --release --manifest-path crates/guatiao-source-julia/Cargo.toml
```

The output is `libguatiao_source_julia.so`, `libguatiao_source_julia.dylib`
or `guatiao_source_julia.dll`. It must be built for the architecture of the
Julia it runs: on Windows ARM64, where Julia ships only for x64, build with
`--target x86_64-pc-windows-msvc` and run an x64 host.

## Using it

A manifest beside the package, `jl_greeter.guatiao`:

```toml
type = "julia"
package = "JlGreeter"
kinds = ["greeter", "counter"]
paths = ["."]
```

and the host:

```rust,ignore
let mut config = Map::new();
config.set("dirs", list(["examples/julia_provider"]));
config.set("load_path", list(["bindings/julia", "examples/greeter_kind/julia"]));
config.set("julia", "/opt/julia-1.13.2");   // or JULIA_BINDIR, or julia on PATH
registry.add_source_file(Path::new("libguatiao_source_julia.so"), &config)?;
registry.refresh();                          // starts Julia, opens JlGreeter
let hello = registry.offer::<dyn Greeter>("JlGreeter_hello").unwrap()?;
```

`AGENTS.md` beside this file is the full contract: settings, manifests,
what each slot does, refusals, signals and what is not possible.

## Costs

Julia's own: the first refresh that opens a package starts Julia and loads
`Guatiao` and the package, 5 to 7 seconds with warm caches and 7 to 18 the
first time a depot precompiles them; the first call of a slot compiles it
(up to half a second); later calls take 2 to 4 microseconds. Measured on
Windows x64 (emulated) and Linux aarch64, Julia 1.10 and 1.13: `AGENTS.md`
has the table.

## Testing

```bash
cargo build --manifest-path crates/guatiao-source-julia/Cargo.toml
GUATIAO_JULIA=/opt/julia-1.13.2 GUATIAO_LIBRARY=target/debug \
  cargo test --manifest-path crates/guatiao-source-julia/Cargo.toml
```

`GUATIAO_JULIA` names the installation (else `JULIA_BINDIR` or the `julia`
on `PATH`); without one the cases needing Julia state a skip, which
`GUATIAO_REQUIRE_ALL=1` makes a failure. `GUATIAO_LIBRARY` names a guatiao
build with `load` for the C host to link. Each case runs in a process of
its own under a time limit; packages precompile into a depot under the
test's target directory.

Every case passes with Julia 1.10 and 1.13 on Windows x64 (emulated on
ARM64), Linux aarch64 and macOS x64. Linux x64 and Apple silicon are not
tested.

## Licence

MPL 2.0, as the rest of guatiao.
