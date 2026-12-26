# Lua: host and provider

Lua plays both parts. As a **provider** it writes a library, a Lua module
returning a table, that the `guatiao-source-lua` source serves to a host in any
language. As a **host** it loads libraries written in any language and
calls their providers, through the `guatiao` module a stock Lua
interpreter requires. Both read kinds from their descriptions
(`<crate>.kinds.json`, [Encodings](encodings.md)), so a kind is never
written out again in Lua.

The source is a [bridge to another language](language-bridges.md): Lua
is its engine, on a thread of its own, and its libraries come and go
with the host's `refresh()`.

## Building

Nothing is downloaded prebuilt: both are built from the repository with
cargo and a C compiler.

```bash
# The source: Lua 5.4 built in (or --no-default-features --features lua55,source / luau,source)
cargo build --release --manifest-path crates/guatiao-source-lua/Cargo.toml

# The module, for the Lua that will load it (lua54, lua55 or luajit)
cd bindings/lua/guatiao && luarocks make --local
cargo build --release --manifest-path bindings/lua/guatiao/Cargo.toml --no-default-features --features lua55
```

`luarocks make` picks the feature for the Lua LuaRocks runs for. Built
with cargo, the module is `libguatiao_lua_module.so`
(`guatiao_lua_module.dll`, `libguatiao_lua_module.dylib`): copy it as
`guatiao.so` (`guatiao.dll`) somewhere on `package.cpath`.

## As a provider

A library is a module returning a table. Its `providers` name its
providers: each a table of methods named for the slots of the kinds it
serves, called with `:` so `self` is the provider.

```lua
-- greeters.lua
local guatiao = require "guatiao"

local M = { _VERSION = "1.0.0" }

local Hello = { name = "Hello, in Lua", kinds = { "greeter", "counter" }, asked = 0 }

function Hello:greet(name)
  if name == "" then return nil, "nobody to greet" end
  return { greeting = "hello, " .. name }
end

function Hello:check(config)          -- a map lent for the call: changed in place
  config.name = config.name or "ana"
  return true
end

function Hello:start(listener)        -- an object handed over; answers one of `conversation`
  return setmetatable({ listener = listener, said = {} }, Chat)
end

function Hello:count()
  self.asked = self.asked + 1
  return self.asked
end

M.providers = { hello = Hello }       -- served as `greeters_hello`
return M
```

and its manifest beside it:

```toml
# greeters.guatiao
type = "lua"
module = "greeters"
kinds = ["greeter", "counter"]
paths = ["."]
```

- **Identity.** The id is the manifest's `module`; the version its
  `version`, else the module's `_VERSION = "..."`, read as a literal
  without running it. A provider's id is `<module>_<key>`.
- **Slots.** A provider's functions under the slots' names, through its
  metatable, so a class serves as well as a table. A slot left out is
  null in the table, and a caller in Rust runs the kind's default; a
  required one left out refuses the library, naming it.
- **Refusals.** `return nil, "why"` is `GUATIAO_ERR_BAD_VALUE` in those
  words; `guatiao.error("not_found", "why")`, returned or raised, carries
  its status; any other error is `GUATIAO_ERR_INTERNAL` with its message.
- **Objects.** A slot answering an object returns a table of that kind's
  methods; an object handed in is a handle whose methods are its kind's
  slots (`listener:heard("one")`). A buffer to write into is a
  `guatiao.buffer`: `dst:write(text)` answers how many bytes fit.
- **Isolation.** Each library runs in an environment of its own, with its
  own `require`, `dofile` and `loadfile`, which read a file through the
  host (so a registry's check is shown it, and the bytes it accepted are
  the ones run); the file searchers and `package.loadlib` are removed, so
  no code loads from disk any other way. A file opened with `io` is the
  library's data, not code, and is not checked. An edit is run afresh at the next
  refresh, while the old build answers the instances taken from it.
- **Instances from a configuration.** A provider with a `config` (a JSON
  Schema, written as a table) and a `new` is built by a host from a
  configuration: `provider:new(config)` answers the instance, a table
  whose methods serve the slots (`return nil, "why"` refuses), and every
  call on that instance has it as `self`. The host checks the
  configuration against the schema before `new` runs. The provider stays
  callable as itself unless `instances_only = true`.
- **Availability.** A provider with an `available` function is asked
  whether it can run each time a host asks: `provider:available()`
  answers `nil` when it can, or text saying why not.

```lua
local Lamp = {
  kinds = { "greeter" },
  config = {
    type = "object",
    properties = { word = { type = "string" } },
    required = { "word" },
  },
}
Lamp.__index = Lamp

function Lamp:new(config)
  return setmetatable({ word = config.word }, Lamp)
end

function Lamp:greet(name)
  return { greeting = self.word .. ", " .. name }
end

function Lamp:available()
  if not self.plugged then return "the lamp is unplugged" end
end
```

`new` and `available` run under the same limits as a slot.

A host adds the source with where the manifests and the kinds are, and
any limits. The source declares exactly these settings (`dirs`,
`manifests`, `kinds`, `limits`), which a host reads before it maps the
file; a key it does not declare is refused. What is found under `dirs` and `manifests` runs as code in the source. The schema is `crates/guatiao-source-lua/include/lua.settings.json`.

```python
registry.add_source_file("libguatiao_source_lua.so", {
    "dirs": ["/opt/myapp/lua"],
    "kinds": ["/opt/myapp/greeter_kind.kinds.json"],
    "limits": {"operations": 1_000_000, "time_ms": 100, "memory": 64 << 20},
})
registry.refresh()
```

### A kind that grew

A module serving a kind that grew writes the slots it has; the source
fills every generation's word from the host's description and leaves the
rest null ([a kind that grew](language-bridges.md#a-kind-that-grew)). A
handle a host passes in may be older than the description: a slot it lacks
answers `nil` and an error whose `status` is `"unsupported"`. A handle
answers `handle:has("put_many")`, whether its table fills the slot, and
`handle.generations`, how many of the kind's generations it declares (a
kind's own slot of either name is called instead); a slot name the kind
does not have raises. A kind (`guatiao.kinds(...)`) gives its
`floor_hash` and `generations`, the hash of each generation after the
first.

```lua
if basket:has("put_many") then
    assert(basket:put_many(item, 2))
else
    basket:put(item)
    basket:put(item)
end
```

A host in Lua reads a table of any generation the same way: one built
before a slot existed lacks it, one built after the host's description is
read no further.

### Limits

| limit | how Lua keeps it |
| --- | --- |
| `operations` | an instruction count per call; past it the call is stopped at its next instruction, a `pcall` around the loop included |
| `time_ms` | checked at the same count |
| `depth` | the Lua call stack's levels |
| `memory` | the state's allocator, in bytes |

A stop is `GUATIAO_ERR_INTERNAL` (`GUATIAO_ERR_ALLOC` for memory) in words
naming the limit, `stopped at its operations limit (1000000)`, and the
next call runs. Under Luau (`luau` feature) the libraries cannot change
the standard ones, and operations count its interrupts.

## As a host

```lua
local guatiao = require "guatiao"

local kinds = guatiao.kinds("greeter_kind.kinds.json")
local registry = guatiao.registry("my-host", "1.0")
registry:load_file("libderived_greeter.so")
registry:add_source_file("libguatiao_source_lua.so", { dirs = { "lua" }, kinds = { "greeter_kind.kinds.json" } })
registry:refresh()

for _, p in ipairs(registry:providers("greeter")) do
  local greeter = registry:bind(p.key, kinds.greeter)
  local answer, err = greeter:greet("ana")        -- nil, guatiao.error for a refusal
  print(p.key, answer and answer.greeting or tostring(err))
  greeter:greet_into("bo", { heard = function(self, what) print("heard", what) end })
end
```

- `registry:source_file_settings(path)` answers the JSON Schema a source
  file declares for its configuration, without mapping it, or `nil, err`
  (`err.status` is `not_found`, `wrong_kind` or `bad_value`).
- A slot that can fail answers `nil, err` (`err.status`, `err.message`),
  one that cannot raises; a slot left out answers `unsupported`.
- An object argument is a handle, or a Lua table of the kind's methods.
- `registry:create(key, kind, config)` builds an instance of a provider
  that takes a configuration, as a handle like `bind`'s, released when the
  handle is collected; a configuration the schema or the provider refuses
  answers `nil, err`. `registry:available(key)` answers `true`, or
  `false, reason`.
- [`examples/lua_host/host.lua`](https://github.com/Boriken-Dev/guatiao/blob/main/examples/lua_host/host.lua)
  calls every slot of every greeter, in Rust, C, Python and Lua.

## Values

| guatiao | Lua |
| --- | --- |
| absent | `nil`; `guatiao.absent` inside a table, and for a slot's borrowed value argument, where `nil` is a null value (no value at all where the argument is `nullable`) |
| null | `guatiao.null` (the same light userdata as `cjson.null`) |
| bool | boolean |
| number | an integer or a float when one holds its text exactly; else a `guatiao.number` keeping the text (`tostring` gives it, arithmetic goes through its float) |
| text | a string; a string that is not UTF-8 goes back as bytes |
| bytes | a `guatiao.bytes` (`tostring`, `#`) |
| list | a table `1..n` (`guatiao.list{...}` marks one, so an empty one stays a list) |
| map | a table keyed by text, its order kept; a plain one goes in byte order |

Every value of the shared wire vectors comes back as it went.

## Secrets

A secret built in the wiping allocator is overwritten when guatiao frees
it. A Lua string read out of it cannot be wiped: Lua interns short
strings and keeps every string until it collects it.

Lua's source and module serve and call kinds through the core's tables
built at run time, which honour a description's `"sensitive": true`: the
answer is kept in the wiping allocator until it becomes a Lua value, and
a text answer becomes a Lua string, which nothing can wipe. A refusal from
a sensitive slot reaches the script with its status and the message
`[sensitive]`; its words are never copied out.

## What Lua cannot do

- **Build provider instances from a configuration.** A provider is one
  table; a kind's `create` is not served.
- **Be called back between calls.** A table handed to a slot as an object
  is called, from whichever thread the provider uses (a Lua library served
  by the source runs on its own), while the interpreter's thread is inside
  a call to a provider: it is waiting there, so the calling thread runs
  the table in its place, and a table may call the same handle again.
  Called when the interpreter is in no call (a provider pushing from a
  thread of its own between calls, or during `refresh`), it is refused
  `GUATIAO_ERR_BUSY` at once; so is one that waits more than five seconds
  for another thread's call. A host that wants events drains them by
  calling a slot, such as one that waits.
- **Stop inside one library call.** Limits are checked between
  instructions: one long `table.sort` or `string.rep` runs to its end
  (the memory limit bounds what it builds).
- **Register a provider in its own process.** A Lua host loads libraries
  and sources; serving Lua takes the source.
- **Load the module into Luau**, which has no C modules, or **run the
  source on LuaJIT**, whose instruction count is not kept in compiled
  code.

## Checking what is loaded

A host that must know what it runs sets a check on its registry. Every file
the registry opens afterwards is read once, hashed, shown to the check and
mapped from those same bytes, so a file replaced while the check runs
changes nothing:

```lua
reg:set_verify(function(file)
  if not pinned[file.digest] then
    return false, file.path .. " is not pinned"      -- nothing of it runs
  end
  return true                                        -- only true accepts
end, { placement = "copy", dir = "/var/lib/myapp/verified" })
local loaded, why = reg:load_file("/opt/myapp/plugins/libgreeters.so")
-- loaded.verified: digest, reused, copy, allowances
```

`file` is a table of `role`, `path`, the exact `data` (a string), `sha256` and
`digest`. Only `true` accepts: a check that returns nothing, `nil` or
anything else refuses, and the refusal says what it answered. A refused
`load_file` answers `nil, why`; `reg:set_verify(nil)` stops checking. The
check runs on the Lua host's own thread only: a file a source reads on a
thread of its own (a JavaScript, Lua or Rhai library's script, read by
that source's engine) is refused in words and that library does not load
under the check. What the check does not cover is on the
[main page](index.md#what-the-check-does-not-cover).
