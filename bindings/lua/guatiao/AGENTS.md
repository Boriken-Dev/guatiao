# `guatiao` for Lua — API header

Header-file-style reference for the Lua module `guatiao`: every function
with its arguments, answers and gotchas, so it can be used without
reading its source. It ships beside the module's sources and is
self-contained. Development documentation lives with the source at
<https://github.com/Boriken-Dev/guatiao>.

A loadable module (`luaopen_guatiao`), built with cargo against the Lua
that loads it: features `lua54` (default), `lua55`, `luajit`, exactly
one. The guatiao library is linked in: no `GUATIAO_LIBRARY` is read. The
rockspec `guatiao-dev-1.rockspec` builds it with `luarocks make`.

## The module table

| name | is |
| --- | --- |
| `registry(id, version)` | a registry, for a host named `id` |
| `kinds(source)` | loads kind descriptions: a file, or JSON text starting with `{`; answers every kind known, by name |
| `kind(name)` | one kind known: `.name`, `.object`, `.slots` (names, in table order) |
| `null` | guatiao's null: the NULL light userdata, the same value as `cjson.null` |
| `absent` | absent inside a table; `nil` stands for it elsewhere, but for a slot's borrowed value argument, where `nil` is a null value |
| `list(t)`, `map(t)` | `t`, or a new table, marked a list or a map |
| `bytes(s)` | `s` as bytes rather than text: `tostring`, `#` |
| `number(x)` | an exact number from text: a Lua number when one holds it exactly, else a `guatiao.number` (`tostring` gives the text; `+ - * /`, `<`, `<=` through its float; `:float()`) |
| `buffer(n)` | `n` zeroed bytes for a slot that writes into a buffer: `#b`, `b:write(s [, at])` answers the bytes written, `b:sub(i [, j])`, `tostring(b)` |
| `error(status, words)` | a refusal: `.status` (its name), `.code`, `.message`, `tostring` |
| `status` | every status by name: `ok` 0, `bad_value` 7, `alloc` 8, `wrong_kind` 9, `not_found` 10, `null` 11, `gone` 12, `unsupported` 13, `busy` 14, `internal` 100 |
| `_VERSION` | the module's version |

## A registry

```lua
reg:load_file(path)              --> {id, version, key, providers} | nil, why
reg:add_source_file(path, config) --> the source's name; raises on refusal
reg:source_file_settings(path)   --> the file's settings schema (a table), unmapped | nil, err
reg:refresh()                    --> {loaded = {...}, retired = {...}, skipped = {...}, refused = {...}, notes = {...}?}
reg:providers([kind])            --> {{key, id, name, library, version, kinds, configured}, ...}
reg:bind(key, kind)              --> a handle; raises when the provider has no table of the kind
reg:create(key, kind, config)    --> a handle over an instance built from config | nil, guatiao.error
reg:available(key)               --> true | false, reason (asked each time)
reg:retire(key)                  --> true; raises on refusal
reg:collect()                    --> the keys of the libraries closed
reg:set_import_search("path")    --> where Windows finds what a file opened from now on imports
reg:import_search()              --> "library" (the default) or "path"
reg:set_verify(check, options)   --> shows every file opened from now on to check(file) first; nil stops it
reg:close()
```

- `import_search`: `"library"` looks beside the file, beside the host's
  executable and in the system directory; `"path"` also in the current
  directory and on `PATH`, as a host adding a Python bridge needs. Unix
  ignores it. Any other word raises.
- `set_verify(check, options)`: verified loading. `check(file)` is shown
  every file the registry opens from now on, `file` a table of `role`
  (`"library"`, `"source"`, `"import"`, `"file"`), `path`, `data` (the exact
  bytes, a string), `sha256` (32 bytes) and `digest` (`"sha256:"` and its
  hex); returning `true` accepts; raising, returning `false` (and, second,
  words) or returning anything else (nothing, `nil`, a number, text: the
  refusal names it) refuses, and nothing of the file is mapped or run.
  `options` is `{ placement = "held" | "copy", dir = ..., allow = {
  "unheld", "shared-copy-dir", "copy-by-path", "changed-declaration" } }`; a
  copy needs `dir`. A refused `load_file` answers `nil, why` (the check's words
  and the digest); an accepted library's table carries `verified` (`digest`,
  `reused`, `copy`, `allowances`). `set_verify(nil)` stops checking. The check
  is called on the thread that set it only: a file a source reads on a
  thread of its own (a JavaScript, Lua or Rhai library's script) is refused
  in words without the check being called, so such a library does not load
  under this check. The function is released with the setting or the
  registry.

- `refresh` entries: `loaded` and `retired` are `{source, id, stamp,
  key}`, `skipped` `{source, id, why}`, `refused` `{source, id, reason}`.
- `config` is a table, converted as a map (lists of paths as plain
  sequences).
- `kind` is a `guatiao.kind` or a kind's name.
- `configured` is true for a provider built from a configuration, which
  this module does not call.

## A handle

A bound provider, or an object a slot answered: its methods are its
kind's slots, `h:greet("ana")`.

- **Arguments**, by the slot's description: numbers (an integer argument
  takes an integral float or a `guatiao.number` too, refused when it does
  not fit), booleans, text, bytes (a string or `guatiao.bytes`), trees (a
  table; one lent for the call is changed in place), a buffer
  (`guatiao.buffer`, or a size), an object (a handle, handed over or
  lent, or a Lua table of the kind's methods).
- **Answers**: a slot that can fail answers `nil, guatiao.error` for a
  refusal, and `true` for success when it answers nothing; one that
  cannot fail raises. A slot the provider left out answers
  `nil, error("unsupported")`. An object answered is a handle, destroyed
  when collected.
- `h:has(name)`: whether the table fills the slot `name`, no for one it
  leaves null or ends before (a table built before the kind grew), raising
  for a name the kind does not have; `h.generations`: how many of the
  kind's generations the table declares, 1 for one built as the kind was
  born. A kind's own slot named `has` or `generations` is called instead.
  A table of any generation is read: one ending before a generation lacks
  its slots, and nothing past the description's last generation is read.
- A handle handed over to a slot is spent: calling it raises `gone`.

## Values

| guatiao | Lua | back |
| --- | --- | --- |
| absent | `nil`; `guatiao.absent` in a table | either |
| null | `guatiao.null` | |
| bool | boolean | |
| number | an integer or float holding its text exactly (integers to 2^53 under LuaJIT); else `guatiao.number` | a Lua number as its text; NaN and the infinities refused |
| string | string | a string that is not UTF-8 goes as bytes |
| bytes | `guatiao.bytes` | |
| list | a table `1..n`, marked a list | a plain table keyed exactly `1..n` |
| map | a table, marked a map, its order kept | a plain table keyed by text (byte order), or empty |

Refused: a table with mixed or sparse keys, one containing itself, a
function, a coroutine, another userdata.

## Errors

A refusal crossing back is a `guatiao.error`. A Lua table served as an
object answers a call from another thread with `busy` when this thread is
in no call to a provider. Wrong
arguments raise, naming the slot and the argument.

## Gotchas

- **One interpreter, run by one thread at a time.** A Lua table handed
  to a provider as an object is called while this thread is inside a call
  to a provider (`h:slot(...)`): a provider that calls it from a thread of
  its own (a Lua library through the guatiao-source-lua source) runs it on
  that thread, this one being blocked in the call, and the handle may be
  called again from inside the table. Called when this thread is in no
  call (a provider pushing between calls, or during `refresh`), it
  answers `busy` at once. Its table is kept for the process.
- **The module carries the guatiao library**, exporting its C functions
  too: a C library that links guatiao by name finds them here.
- **Build against the interpreter that loads it**: a module built for
  5.4 does not load into 5.5 or LuaJIT.
