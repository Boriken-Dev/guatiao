# `guatiao-source-lua` — API header

Header-file-style reference for the `guatiao-source-lua` crate: a guatiao source
serving libraries written in Lua, and the Lua side of guatiao (values,
kinds, a registry) that the loadable module builds on. It ships inside
the package and is self-contained. Development documentation lives with
the source at <https://github.com/Boriken-Dev/guatiao>.

| feature | adds | default |
| --- | --- | --- |
| `lua54` | Lua 5.4 | yes |
| `lua55` | Lua 5.5 | |
| `luau` | Luau, `sandbox(true)` after the kinds and helpers are made | |
| `luajit` | LuaJIT, with `module` only | |
| `source` | Lua built from its C sources (mlua `vendored`), `guatiao_source` exported | yes |
| `module` | built against the interpreter that loads it (mlua `module`) | |

Exactly one Lua. `source` and `module` exclude each other, as do `source`
and `luajit` (its count hook is not called in compiled code) and `module`
and `luau`. MSRV 1.89. Depends on `guatiao` (`load`), `guatiao-bridge`,
`guatiao-libffi` and `mlua` 0.12. Not published; a
workspace of its own. `crate-type = ["cdylib", "rlib"]`.

The root re-exports everything public: `LuaEngine` (with `source`),
`LuaValues`, `helpers`, `module`, `RegistryView`, `Handle`, `KindView`,
`Refusal`, `BufferView`, `Exact`, `Bytes`, `Absent`, and `mlua`. The root
is `deny(unsafe_code)`; `exports.rs` (`guatiao::source!`) and `baton.rs` (which
lets the thread a provider calls from run the interpreter) alone allow it.

## A library (a `*.guatiao` and its module)

```toml
type = "lua"                      # required: the source that serves it
module = "pkg.greeters"           # required: found as require finds it; the library's id
kinds = ["greeter", "counter"]    # required: every kind its providers serve
paths = ["."]                     # where the module and its own modules are, relative to this file
version = "1.0.0"                 # optional
```

The module is `pkg/greeters.lua` or `pkg/greeters/init.lua` on `paths`.
Without `version`, its first `_VERSION = "..."` outside a comment is read
as a literal, without running it; none is a refusal asking for `version`.

```lua
local guatiao = require "guatiao"
local M = { _VERSION = "1.0.0" }

local Hello = { name = "Hello, in Lua", kinds = { "greeter", "counter" }, asked = 0 }
function Hello:greet(name)                    -- a slot: self is the provider
  if name == "" then return nil, "nobody to greet" end
  return { greeting = "hello, " .. name }
end
function Hello:count() self.asked = self.asked + 1; return self.asked end
function Hello:start(listener)                -- answers an object: a table of its kind's methods
  return setmetatable({ listener = listener, said = {} }, Chat)
end

M.providers = { hello = Hello }               -- served as `pkg_greeters_hello`
return M
```

- **Opening** runs the module in an environment of its own (reads fall
  through to the globals) with its own `require`: `"guatiao"` answers the
  helpers; any other name is searched on `paths` only, run in the same
  environment and kept in the library's own loaded table. Text chunks
  only. Opened afresh on every refresh that sees a new stamp.
- **Refused** (`GUATIAO_ERR_BAD_VALUE`, in words naming the module): not
  a table, no `providers` table, a provider with no `kinds`, a kind the
  manifest does not list, a module `_VERSION` other than the manifest's
  `version`, a required slot with no function (naming it), a kind with no
  description (`GUATIAO_ERR_NOT_FOUND`), and any error the module raises.
- **A provider** is any table: its slots are the functions it has under
  the slots' names, through its metatable, so a class works. Its id is
  `<module>_<key>` (dots made `_`); `name` is shown to a person (default
  the key). A slot it leaves out is null: a Rust caller runs the kind's
  default.
- **Instances from a configuration**: optional keys `config` (a JSON
  Schema as a table, converted as any value) and `new`, called
  `provider:new(config)` (the configuration as a table) and answering the
  instance, a table whose functions serve the slots, or `nil, why`; each
  instance's slots are called with it as `self`, and it is dropped when
  the host's last holder lets it go. A host checks the configuration
  against `config` before `new` runs. `instances_only = true` offers no
  default instance. `config` without `new`, `new` without `config`, or
  `instances_only` without both, refuses the library.
- **Availability**: an optional `available` function, called
  `provider:available()` each time a host asks: `nil` is available, text
  is the reason it is not, a raised error's message the reason too, and
  any other answer (`true` included) is unavailable, saying what it
  answered. Without one the provider is always available. `new` and
  `available` run under the limits, as a slot does.
- **A slot is called** as `provider:slot(args...)`. Arguments: numbers,
  booleans, text as Lua's; `bytes` as a string; a tree as a table (a lent
  one changed in place and read back); `bytes_mut` as a `guatiao.buffer`;
  an object as a handle whose methods are its kind's slots (a lent one
  answers `gone` after the call).
- **Its answer**: the first value, as the slot's answer (`nil` for none);
  an object kind's answer is a table of that kind's methods, held until
  the caller destroys it, or a handle handed back. **A refusal** is
  `return nil, why` (text: `GUATIAO_ERR_BAD_VALUE`; a `guatiao.error`:
  its status) or `error(guatiao.error(status, words))`; any other raised
  error is `GUATIAO_ERR_INTERNAL` with its first line.

## `require "guatiao"` (`helpers`, `module`)

```rust
pub fn helpers(lua: &Lua) -> LuaResult<LuaTable>   // what a library gets
pub fn module(lua: &Lua) -> LuaResult<LuaTable>    // helpers + `registry`: what a Lua host gets
```

| name | is |
| --- | --- |
| `null` | guatiao's null: the NULL light userdata (`cjson.null` is the same) |
| `absent` | absent inside a table (`nil` at the top) |
| `list(t)`, `map(t)` | `t`, or a new table, marked a list or a map |
| `bytes(s)` | `s` as bytes (`guatiao.bytes`: `tostring`, `#`) |
| `number(x)` | an exact number from text (`guatiao.number` when no Lua number holds it), or `x` |
| `buffer(n)` | `n` zeroed bytes for a `bytes_mut` slot: `#b`, `b:write(s [, at])` (bytes written), `b:sub(i [, j])`, `tostring(b)` |
| `error(status, words)` | a refusal: `.status` (name), `.code`, `.message`, `tostring` |
| `status` | every status by name: `ok`, `bad_value`, `alloc`, `wrong_kind`, `not_found`, `null`, `gone`, `unsupported`, `busy`, `internal` |
| `kinds(source)` | loads kind descriptions (a file, or JSON text starting with `{`); answers every kind known, by name (`guatiao.kind`: `.name`, `.object`, `.slots`) |
| `kind(name)` | one kind known |
| `registry(id, version)` | `module` only: a `RegistryView` |
| `_VERSION` | this crate's version |

### `RegistryView` (a Lua host)

`reg:load_file(path)` → `{id, version, key, providers}` or `nil, why`;
`reg:add_source_file(path [, config])` → the source's name;
`reg:source_file_settings(path)` → the JSON Schema a source file declares
for its configuration (with the registry's `import_dirs`) as a table,
without mapping it, or `nil, err` (`err.status` `not_found`, `wrong_kind`
or `bad_value`);
`reg:refresh()` → `{loaded, retired, skipped, refused}` (each a list of
`{source, id, stamp, key}`, `{source, id, why}`, `{source, id, reason}`),
and `notes` (`{source, subject, text, detail}` each) only when a source
said something worth showing that is neither a refusal nor a skip, each
note the first refresh its source answers it;
`reg:providers([kind])` → `{key, id, name, library, version, kinds,
configured}`; `reg:bind(key, kind)` → a handle (`kind` a `guatiao.kind`
or its name); `reg:create(key, kind, config)` → a handle over a new
instance built from `config` (released when the handle is collected), or
`nil, guatiao.error` when the schema or the provider refuses it (an
unknown key or a kind the provider does not serve raises, as for
`bind`); `reg:available(key)` → `true`, or `false, reason`;
`reg:retire(key)`; `reg:collect()` → the keys closed;
`reg:close()`.

### A handle (`Handle`)

`h:slot(args...)` calls the slot: arguments as above (an object argument
is a handle, or a Lua table of the kind's methods, served while the Lua
thread is in a call; a `bytes_mut` one a `guatiao.buffer` or a size). A
handle passed on, handed over or lent, is back in the script's hands
when the call fails, at a later argument or writing a lent table back
after it ran, and after it if it was only lent. A slot that can fail answers `nil, guatiao.error` for a refusal, and `true`
for success when it answers nothing; one that cannot fail raises.
Calling a slot the provider left out answers `unsupported`.
`h:has(name)` says whether the table fills a slot (no for one past a
table built before the kind grew; a name the kind does not have raises)
and `h.generations` how many of the kind's generations it declares; a
kind's own slot of either name is called instead.

## Values (`LuaValues`)

```rust
impl Convert for LuaValues { type Native<'a> = mlua::Value; type Error = mlua::Error; }
pub fn LuaValues::new(lua: &Lua) -> LuaValues
```

| guatiao | Lua | back |
| --- | --- | --- |
| absent | `nil` (top), `guatiao.absent` (in a table) | either; `nil` given for a slot's borrowed value argument is a null value, and no value at all where the argument is `nullable` |
| null | `guatiao.null` | |
| bool | boolean | |
| number | an integer when its text is one Lua holds exactly (64-bit in 5.4 and 5.5, 2^53 in Luau and LuaJIT); a float when the float's shortest text is the text; else `guatiao.number` (its exact text) | an integer or float as its text; NaN and the infinities refused |
| string | string | a string that is not UTF-8 goes as bytes |
| bytes | `guatiao.bytes` | |
| list | a table `1..n`, marked a list | a plain table whose keys are exactly `1..n` |
| map | a table, marked a map, its key order kept | a plain table keyed by text (byte order), or empty; keys added to a marked one go after, in byte order |

Refused: a table with mixed or sparse keys (naming why), one that contains
itself, a function, a coroutine, any other userdata, trees nested deeper
than 512. Every shared wire vector comes back the same.

## The engine (`LuaEngine`, with `source`)

`impl guatiao_bridge::Engine`: `ThreadModel::Pinned` (one `mlua::Lua`,
not `Send`, on the bridge's thread), manifests `*.guatiao` of type `lua` with
`id_key = "module"` and code extension `lua`, `Opened::Described`.

```rust
fn start(host: Host, settings: BridgeSettings<NoSettings>)
    -> Result<BridgeSource<LuaEngine>, ProviderError>
{
    Ok(BridgeSource::pinned(host, settings, "guatiao-source-lua")?.with_mechanism(Arc::new(Libffi)))
}
guatiao::source!(serves = "lua", settings = BridgeSettings<NoSettings>, make = start);
```

## Limits

From the configuration's `limits` (the bridge's `Limits`), per call,
opening a library included:

| limit | kept by |
| --- | --- |
| `operations` | an instruction hook every `min(limit, 1000)` instructions; once past the limit, every instruction, so a `pcall` around the stopped code cannot keep a loop running. Luau: its interrupt, counted per interrupt |
| `time_ms` | the same hook |
| `depth` | the same hook: a frame at that level of the Lua stack (tail calls take none) |
| `memory` | mlua's allocator, for the whole state, in bytes |

A stop is `GUATIAO_ERR_INTERNAL` ("stopped at its operations limit
(200000)"), or `GUATIAO_ERR_ALLOC` for memory; the state answers the
next call.

## Errors

| Lua | status |
| --- | --- |
| `return nil, "why"` | `GUATIAO_ERR_BAD_VALUE` |
| `return nil, guatiao.error(s, w)` / `error(guatiao.error(s, w))` | `s` |
| any other error | `GUATIAO_ERR_INTERNAL`, its first line |
| Lua's own out-of-memory with a memory limit set | `GUATIAO_ERR_ALLOC` |
| a limit | as above |

## Files, read through the host

A library's files (the manifest, the module, every module it `require`s from the library's paths and the kind documents) are read through the host that lists or
opens it (`Host::read_file`, guatiao-bridge's `Manifest::read_file`),
never by their paths. Under the host registry's verified loading each
is shown to its check first as a file (`Role::File`), the bytes it
accepted are the ones run, and a refused file leaves the library
unloaded with the check's words in the refresh report
(`GUATIAO_ERR_REFUSED`). `tests/reads_through_host.rs` keeps `src/` free
of any other read of a file.

## The C surface

```c
guatiao_status guatiao_source(const guatiao_host_info *host,
                              const guatiao_value *config,      /* a map, or null */
                              const guatiao_source_info **out,
                              guatiao_provider_error *err);
```

As `guatiao.h` declares any source's entry. The file declares
`source=lua`, so a scan reports it as a source and never maps it as a
library. A configuration that is not a map is `GUATIAO_ERR_WRONG_KIND`.
The file declares its settings as `guatiao_source_settings`
(`include/lua.settings.json`, the schema of the bridge's `BridgeSettings`:
`dirs`, `manifests`, `kinds` and `limits`), which a host reads before it maps the file: a configuration that
does not fit, a key the schema does not declare included, is
`GUATIAO_ERR_BAD_VALUE` and runs none of the file's code. What is found under `dirs` and `manifests` runs as code in the file; a
configuration that gives a setting at other than its default is told with
a note on the first refresh.

## Gotchas

- **One state, shared globals.** Each library has its own environment,
  but `_G` and the standard libraries are shared: a library that changes
  `string` changes it for every library (not under Luau's sandbox).
- **A Lua table handed to a slot as an object is called while its
  interpreter's thread is inside a call to a provider** (`handle:slot(...)`).
  A provider that calls it from a thread of its own, such as a Lua library
  behind the source, runs it on that thread: the interpreter's thread is
  blocked in the call and runs no Lua, so the calling thread takes the
  interpreter for the table's method and hands it back. Calls from several
  threads take turns; one that waits more than five seconds, or that comes
  when the interpreter's thread is in no call (a provider pushing from a
  thread of its own between calls, or while the host is in `refresh`),
  answers `GUATIAO_ERR_BUSY` at once, since nothing would run the
  interpreter. The same handle may be called from inside the table. Lua
  code that runs in the table sees another OS thread than the one that
  made the state. Its served tables are kept for the process (one per
  kind and set of methods, per state), since an object may be destroyed
  after its state is gone; one destroyed when no thread can run the state
  is dropped by the next thread that does.
- **A limit is checked between instructions**: one long library call runs
  to its end.
- **Luau on Windows ARM64**: a release build crashes creating the state
  when Luau's C++ is compiled at `/O2`; build with `CXXFLAGS=/O1`. The
  variable alone does not rebuild Luau: `cargo clean --release -p
  mlua-sys` first.
- **`cargo test` does not build the file**: `cargo build` first, or the
  tests adding it by file state a skip.
