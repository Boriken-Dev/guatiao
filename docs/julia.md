# Julia: host and provider

Julia plays both parts. As a **host** it loads libraries written in any
language and calls their providers; as a **provider** it writes a
library, structs with methods for a kind's functions, that a host in the
same process calls, whatever language the host is written in. Both use
the package `Guatiao`: `ccall` over the ABI, for Julia 1.10 and later,
with nothing to compile, no dependency outside Julia's standard library,
and no native code of its own.

```julia
using Pkg
Pkg.add(url = "https://github.com/Boriken-Dev/guatiao", subdir = "bindings/julia/Guatiao")
```

The package loads the guatiao library on its first native call: the one
`Guatiao.use_library(path)` named, else `GUATIAO_LIBRARY` (a file or a
directory), else the platform's library search. The library must be built
for the Julia process's architecture; there is no Julia for Windows on
ARM64, so an x64 Julia there needs an x64 build.

## A kind, declared once

A kind is the table its C header declares. In Julia it is an abstract
type and a generic function per slot, declared with `@kind` from the
header: the slots in the header's order, what each takes and answers as
type annotations, and the floor hash the header defines.

```julia
module GreeterKind
using Guatiao: @kind, Lent, Taken, MapRef

@kind Listener floor_hash = 1867921573 object = true begin
    @required heard(what::String)::Nothing
end

@kind Conversation floor_hash = 2769624503 object = true begin
    @required @fallible say(what::String)::Nothing
    @required read(dst::Lent{Vector{UInt8}})::Int64
    @required turns()::Int64
end

@kind Greeter floor_hash = 2032737757 begin
    @required @fallible greet(name::String)::MapRef
    shout(name::String)::String
    @fallible start(listener::Taken{Listener})::Conversation
    @fallible greet_into(name::String, listener::Lent{Listener})::Nothing
    @fallible greet_from(config::Taken{MapRef})::MapRef
    @fallible check(config::Lent{MapRef})::Bool
end
end
```

`@required` marks the slots every provider fills; the rest are optional,
which a provider may leave out. The floor hash covers every slot.
`@fallible` marks a slot ending in `guatiao_provider_error *err`. A slot
is found by its position, so its Julia name is free. `MapRef` answers a
map, `String` a text, `Nothing` nothing; `Lent{MapRef}` is the caller's
map changed in place, `Taken{MapRef}` one handed over; an object kind is
`Taken{K}`, `Lent{K}` or an answer `K`.

`@kind Greeter` also defines `GreeterRemote <: Greeter`, whose methods of
`greet`, `shout` and the rest call a table's slots. Code written against
the kind (`f(g::Greeter)`) takes a remote or a Julia provider alike.

A kind that has a description (the `<crate>.kinds.json` a kind crate
commits beside its header) can be declared from it at run time instead:
`Guatiao.kinds_of(read("greeter_kind.kinds.json", String))` evaluates the
same `@kind` declarations into a module of its own and answers each kind
by name; the library reads the JSON, so no JSON package is needed. A
library built with `#[derive(Provider)]` carries the document itself:

```julia
kinds = Guatiao.kinds_of(Guatiao.kind_descriptions(reg, "derived_greeter_hello"))
g = Guatiao.bind(reg, "derived_greeter_hello", kinds["greeter"])
greet = getfield(parentmodule(kinds["greeter"]), :greet)
Base.invokelatest(greet, g, "ana")   # declared after this code was compiled
```

**A kind that grew** ([growing a kind](kinds.md#growing-a-kind)) marks
each slot added after it was born `@since n`, the generation it came in,
and names each later generation's hash, the header's
`<KIND>_GENERATION_<n>`, in `generations`:

```julia
@kind Shelf floor_hash = 1144830774 generations = [2999282920] begin
    @required count()::UInt64
    @required @fallible pack(basket::Taken{Basket})::UInt64
    @since 1 capacity()::UInt64
end
```

A later slot is optional: `@required @since 1` is refused in words when
the macro runs, as are `@since 0`, a slot of an earlier generation after
a later one, a generation left out and hashes of another count.
`Guatiao.kind_generation_hash("shelf", 1)` asks the library for a hash;
`kinds_of` declares `since` and `generations` from a description. A
remote binds a table of any generation: one built before a slot existed
lacks it (`Guatiao.has(r, :capacity)` is false, a call answers
`Unsupported`), and nothing past this declaration's last generation is
read; a size ending inside a generation, a word holding another hash and
a word of 0 beside a filled slot are `FloorMismatch`, naming the kind and
the generation. `Guatiao.generations(r)` says how many of the kind's
generations the table declares, an object handed to a provider included.
A table served from Julia fills every generation's word and leaves null a
slot its provider has no method of.

## As a host

```julia
using Guatiao, GreeterKind

reg = Registry("my-host", "1.0")
Guatiao.scan_dir(reg, "/opt/plugins"; rules = "kind=greeter")

g = Guatiao.bind(reg, "derived_greeter_hello", Greeter)
answer = GreeterKind.greet(g, "ana")          # a Value: Dict("greeting" => "hello, ana")
close(answer)

config = Value(Dict("name" => "bo"))
GreeterKind.check(g, config)                  # lent: filled in where it stands

ear = Ear()                                   # any struct with a method of heard
chat = GreeterKind.start(g, ear)              # handed over; a conversation back
GreeterKind.say(chat, "hi")
close(chat)                                   # its destroy slot

inst = Guatiao.create(reg, "derived_greeter_shouter", Dict("prefix" => "hey"))
GreeterKind.greet(Guatiao.bind(inst, Greeter), "ana")
close(inst)
close(reg)
```

The registry answers plain Julia data (`providers`, `libraries`, `best`,
`why_not`); `create` checks a configuration against the provider's schema
before the provider sees it. A table whose floor hash is not the kind's is
refused before anything in it runs (`FloorMismatch`); a slot the provider
leaves out answers `Unsupported`, which `Guatiao.has(g, :shout)` asks
first. A refusal is a `GuatiaoError` with the provider's status and words.

A settings screen lists every provider of every loaded library at once,
none of them built, with `Guatiao.catalog(reg)` (a vector of `Dict`s, best
first: what `providers` holds plus availability, `config`, `meta`, the
library's `digest` or a `digest_error`), and takes the form to show one with
`GuatiaoIntake.provider_form(get(entry, "config", nothing), get(entry, "meta", nothing))`.

Libraries that come and go are a **source**: `watch_dir!` makes a
directory one, `add_source_file!` adds a bridge to another language (the
guatiao-source-py bridge serves Python modules), and `refresh!` makes the
registry agree with every source when the host asks. A source file may
declare the settings it accepts: `Guatiao.source_file_settings(reg, path)`
answers that JSON Schema as a `Dict` without mapping the file (the
registry's `import_dirs` property is added), `add_source_file!` refuses a
configuration that does not fit it with `BadValue`, in the schema's words,
before running any of the file's code. `retire!`, `unload!`
and `collect!` take a library out, unmapping it when it agrees.

## As a provider

A provider is a concrete struct with methods for its kinds' functions,
dispatching on it; `@provider` says what it serves. A configuration is a
struct, its schema read from its fields.

```julia
module JlGreeter
using Guatiao, GreeterKind
import GreeterKind: greet, count

struct Hello <: Greeter
    asked::Threads.Atomic{Int}
end
Hello() = Hello(Threads.Atomic{Int}(0))

function greet(::Hello, name::String)
    isempty(name) && throw(Guatiao.GuatiaoError(Guatiao.BadValue, "nobody to greet"))
    return Dict("greeting" => "hello, $name")
end
count(h::Hello) = Threads.atomic_add!(h.asked, 1) + 1

@provider Hello serves = (Greeter, Counter) display_name = "Hello, in Julia"

Guatiao.@config struct ShouterConfig
    "What every greeting starts with."
    prefix::String
end

struct Shouter <: Greeter
    prefix::String
end
Shouter(c::ShouterConfig) = Shouter(c.prefix)
greet(s::Shouter, name::String) = Dict("greeting" => "$(s.prefix) $(uppercase(name))")

@provider Shouter config = ShouterConfig
end
```

- A struct subtypes the one kind it serves, or names several in `serves`
  (Julia has single inheritance). A required slot it has no method for is
  refused when the library is built.
- With no `config`, the struct's `T()` is the provider's one instance.
  With `config = C`, the host's configuration is checked against
  `Guatiao.schema(C)` and the instance is `T(c::C)`. `Guatiao.@config` is
  `@kwdef` that also puts each default and docstring in the schema.
- A method that throws answers a status: a `GuatiaoError` crosses as its
  status and words, anything else as `Internal`. Nothing thrown crosses
  into C.
- An answer is built in the allocator the caller carried in. An instance
  or object with a `close` method is closed when its host destroys it.

**The package is the library.** `Guatiao.library_of(JlGreeter)` takes its
id from the module's name, its version, authors, description and licence
from its `Project.toml`, and its providers from the `@provider`
declarations, in order; a module loaded from no package is refused unless
a version is given. `Guatiao.register_library(reg, JlGreeter)` registers
it, and any host in this process, Rust, C, Python, Go or Julia, calls its
providers through the same tables it calls any library's through.

## Serving Julia to any host

`guatiao-source-julia` is a source file, built from this repository, that
serves Julia packages to a host in any language: the host adds the file
and refreshes, and calls the package's providers through the same tables
as any library's.

```bash
cargo build --release --manifest-path crates/guatiao-source-julia/Cargo.toml
```

Build it for the Julia's architecture (on Windows ARM64, where Julia ships
only for x64, `--target x86_64-pc-windows-msvc`, with an x64 host). A
manifest beside the package names it:

```toml
type = "julia"
package = "JlGreeter"            # the module; the library's id
kinds = ["greeter", "counter"]
paths = ["."]                    # directories holding the package, put on LOAD_PATH
```

```rust,ignore
let mut config = Map::new();
config.set("dirs", list(["examples/julia_provider"]));
config.set("load_path", list(["bindings/julia", "examples/greeter_kind/julia"]));
config.set("julia", "/opt/julia-1.13.2");   // else JULIA_BINDIR, else julia on PATH
registry.add_source_file(Path::new("libguatiao_source_julia.so"), &config)?;
registry.refresh();
```

Nothing links Julia: the file opens libjulia when the first library
opens, never when it is added or a refresh only lists. Julia runs once per
process, on a thread of its own parked in a GC-safe region between
requests, and the host calls a provider's slots from any thread, which
Julia adopts. A second source shares that Julia, and one asking for
another installation, `project` or core `library` is refused; so is a
process already running Julia: a Julia host registers its packages itself.
A package changed after it was loaded is refused with a note that its new
version needs a new process, and the old build serves on. Starting costs
Julia's own load time, seconds, more the first time a depot precompiles
`Guatiao` and the package; Julia takes the process's signal handlers.
[`crates/guatiao-source-julia/AGENTS.md`](https://github.com/Boriken-Dev/guatiao/blob/main/crates/guatiao-source-julia/AGENTS.md)
has the settings, the refusals and the measured costs.

## Secrets

A secret lives in the wiping allocator, which overwrites every block
before releasing it:

```julia
token = Value(Dict("user" => "alice", "token" => "t0ken"); alloc = wiping_alloc())
repr(token)                             # "Guatiao.Value([sensitive])"
reveal(token["token"]) do bytes         # a read-only RevealedBytes view, no copy
    use(bytes)
end
close(token)                            # overwritten, then freed
```

- `is_sensitive(n)` says whether any part of `n`'s tree lives in
  `wiping_alloc()`; `show` prints `Guatiao.Value([sensitive])`. `wipe!(v)`
  overwrites every byte of a tree in any allocator and frees it, leaving
  `v` holding `nothing` (`null`).
- `reveal(f, n)` passes `f` a read-only `RevealedBytes`
  (`AbstractVector{UInt8}`) over the string's, number's or bytes' own
  memory, valid only while `f` runs (accessing it afterwards throws
  `InvalidStateException`; writing to it throws `ArgumentError`). While
  `reveal` runs, `close`, `wipe!`, handing the value to a slot, lending
  it and every write to it throw `InvalidStateException`. Of a view
  borrowed from outside a `Value` (a provider's argument, a registry
  schema), `reveal` reads a private copy in `wiping_alloc()` wiped when
  `f` returns. The view is for the calling task only (its ended flag is
  not locked, so another task holding it can read just after `f`
  returns), exposes no `pointer`, and prints its length, never its bytes
  (`show`, `display`, a logger).
- While a value is lent to a slot, `reveal`, `close`, `wipe!`, writes, and
  borrowing or lending it again throw `InvalidStateException`.
- `@sensitive` on a `@kind` slot (or `"sensitive": true` in a kind
  description; not part of the floor hash) makes the caller name
  `wiping_alloc()` in its carrier and answer a `Value` kept there, a
  text answer (`::String`) included, never a Julia `String`; a Julia
  provider builds its answer there (and may return a `String` or a
  `Value` holding a string for a sensitive text slot).
  A refusal of a sensitive slot is freed unread and wiped, with any
  answer it wrote, and raises a `GuatiaoError` whose message is
  `[sensitive]` (the status is kept); a Julia provider builds its
  refusal in the wiping allocator, and a sensitive slot that cannot fail
  logs `[sensitive]`, never the words. Text, bytes, map, list and value
  arguments the caller builds from Julia data for a sensitive slot are
  made in the wiping allocator; a `Value` you hold is passed as it is.
- **What Julia cannot wipe**: a Julia `String` (`n[]`, `decode(String,
  n)`, `String(collect(bytes))`) is immutable and kept until collected,
  and a Julia provider's own `String`. Keep a secret in a `Value` and
  read it through `reveal`. The `Vector{UInt8}` `to_wire` returns, and
  any `decode` into `String`, `Vector{UInt8}` or a number, are Julia
  memory too (`to_wire` builds a secret's bytes in the wiping allocator,
  then copies them out); `fill!` the vector when done. A `decode` error
  about a secret names the tag, never the text.

## Threads

A slot a Julia provider or object serves runs on the thread that calls
it, a thread Julia did not start included: Julia adopts it, and nothing
is queued, so a library's own threads call Julia at once, and a provider
guards what it shares as any Julia value shared between tasks does.

Every call this package makes that can run a library's code is made in a
**GC-safe region**. A callback arriving on another thread may allocate
enough to start a collection, which waits for every Julia thread to reach
a safepoint; a thread blocked in a plain `ccall` never reaches one, and
the process hangs. A host's own `ccall` into C that may call back from
another thread does the same (`ccall(:jl_gc_safe_enter, Int8, ())`
before, `jl_gc_safe_leave` after, with its arguments converted and rooted
first).

## What Julia does not do that Python does

- **Load a changed package again.** guatiao-source-py imports an edited
  module afresh; Julia cannot unload or redefine a module, so
  guatiao-source-julia serves the version a process loaded, and a new
  version needs a new process.
- **Read a kind from a class.** Python reads a `Protocol` class's
  annotations when it runs; a Julia kind is a macro over the slot list,
  and a provider's struct cannot list the kinds it serves by inheritance
  beyond one: `serves` names them.
- **Read a struct's defaults.** A dataclass's defaults are data; a
  `@kwdef` struct's are code, which `Guatiao.@config` records.
- **Build without limit.** A library's entry and its providers' `create`
  and `available` take no context naming them, and Julia makes no C
  function from a closure, so each comes from a fixed pool: 64 libraries
  and 256 providers per process.
- **Run on Windows ARM64.** Julia ships no build for it; an x64 Julia
  there runs under emulation, against an x64 build of the library.
- **Run a kind's default body** for a slot a provider leaves out, as a
  Rust caller does: a remote answers `Unsupported`, as in Python, Node and
  Go.

## The examples

- `examples/julia_host/host.jl` scans for greeters in any language,
  registers the Julia library, optionally adds the guatiao-source-py bridge, and
  calls every slot of the kind; its README has the commands.
- `examples/julia_provider/JlGreeter/` is the library above, and
  `jl_greeter.guatiao` the manifest guatiao-source-julia serves it by.
- `examples/greeter_kind/julia/GreeterKind/` declares the greeter kinds.
- `bindings/julia/Guatiao/test/generations.jl` declares the shelf kinds
  after they grew and as they were born, reads the Rust shelves of both
  generations, and has Rust read shelves written in Julia through
  `examples/shelf_caller`.

## Checking what is loaded

A host that must know what it runs sets a check on its registry. Every file
the registry opens afterwards is read once, hashed, shown to the check and
mapped from those same bytes, so a file replaced while the check runs
changes nothing:

```julia
Guatiao.set_verify!(reg, placement = :copy, dir = "/var/lib/myapp/verified") do file
    Guatiao.digest(file) in PINNED || error("$(file.path) is not pinned")  # nothing of it runs
end
report = Guatiao.load_file(reg, "/opt/myapp/plugins/libgreeters.so")
report["loaded"]["verified"]   # digest, allowances, copy
```

The check is given a `Checked` (`role`, `path`, the exact `data`, `sha256`).
Only returning exactly `true` accepts; throwing, or any other answer
(`nothing`, `false`, `1`), refuses, and the refusal names the answer. A
refusal's report is `Dict("failed", "digest")`; `set_verify!(reg, nothing)`
stops checking.

The check may run on any thread, two at once: a library written in Rhai,
JavaScript or Lua is read on its source's own thread, and Julia adopts it for
the call. The check guards what it shares, and a call it makes on its own
registry is answered `Busy`. The callback state lives until the core releases
the setting, once after the last check, possibly on another thread. What the
check does not cover is in [the overview](index.md#what-the-check-does-not-cover).
