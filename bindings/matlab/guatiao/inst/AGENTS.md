# guatiao (MATLAB and GNU Octave) — API header

MATLAB and GNU Octave bindings over the `guatiao` C ABI:
https://github.com/Boriken-Dev/guatiao/
Self-contained — this file ships in the package, so it names no
repository path.

The `+guatiao` package of `classdef` and functions, in the subset both
MATLAB (R2024a or later) and GNU Octave (8.4 or later) run, over one C MEX
gateway, `guatiao_mex`, which the package calls and nothing else should.
64-bit platforms (Octave also on 32-bit ARM). It carries no guatiao
library: one is opened at run time.

## Building the gateway

The package ships the gateway's C sources (`src/`). An Octave package
installed with `pkg install` builds it at install (its `src/Makefile`);
from a folder or a MATLAB toolbox, run once:

```matlab
guatiao.build()                         % mex (MATLAB) or mkoctfile --mex (Octave)
guatiao.build('FfiDir', 'C:\vcpkg\installed\x64-windows-static-md')
```

`guatiao.build(...)` options: `'Output'` (folder for the MEX file, default
the package's), `'FfiDir'` (a libffi prefix with `include/` and `lib/`,
default `GUATIAO_FFI_DIR`, else the compiler's own search), `'Strict'`
(warnings as errors, gcc and clang), `'Flags'` (a cell of further
arguments), `'Verbose'`. It needs a C compiler the host supports and
libffi: `libffi-dev` / `libffi-devel` on Linux, the SDK's on macOS,
Octave's Windows bundle carries its own, MATLAB with Visual C++ takes
vcpkg's `libffi:x64-windows-static-md`. Answers the file written.

## Finding the native library

The package and its sub-packages each call their own library:
`guatiao.*` the `guatiao` library, `guatiao.serde.*` `guatiao_serde`,
`guatiao.intake.*` `guatiao_intake`, through the one gateway. Nothing
native is touched until the first call that needs a library; then:

1. `guatiao.use_library(path)` (`guatiao.serde.use_library`,
   `guatiao.intake.use_library` for theirs), called before that first
   call: a file exporting the library's functions, whatever it is called,
   or a folder. Naming another file once one is loaded raises
   `guatiao:Busy`.
2. For `guatiao_serde` and `guatiao_intake`, `GUATIAO_SERDE_LIBRARY` /
   `GUATIAO_INTAKE_LIBRARY`: a file, taken as it is, or a folder holding
   the library under its platform name.
3. `GUATIAO_LIBRARY`: a folder holding `guatiao.dll` / `libguatiao.so` /
   `libguatiao.dylib` (or `guatiao_serde.dll` and so on), or a file: taken
   as it is for `guatiao`, and for the others when it exports their
   functions (an application's own library carrying several surfaces),
   else their library beside it.
4. The platform's own search, by file name.

Not found raises `guatiao:NotFound:library`; an export the loaded build
lacks raises `guatiao:Unsupported:symbol` naming its feature when it is
used. `guatiao.has_export(symbol, library)` asks (`library`: `'guatiao'`,
`'guatiao_serde'`, `'guatiao_intake'`). A library stays loaded for the
session, and so does the gateway (it locks itself; `clear mex` does not
unload it). The library must be built for the process's architecture (an
x64 MATLAB or Octave on Windows ARM64 loads x64 DLLs).

## Errors

Every failure is an `MException` whose identifier is
`guatiao:<Status>[:<detail>]`: `OK` 0, `BadValue` 7, `AllocFailed` 8,
`WrongKind` 9, `NotFound` 10, `NullArgument` 11, `Gone` 12, `Unsupported`
13, `Busy` 14, `CheckRefused` 15 (a host's check refused a file a library asked
it to read), `Internal` 100 (`guatiao.statuses()` is the table). Details:
`parse` (a document that does not parse), `unparsed` (text a time grammar
refuses), `malformed`, `noSchema`, `notASchema`, `invalid` (the wire
and its channels), `closed` (a closed value, registry, instance, remote
or receiver),
`library`, `symbol`, `floor` (a table not the kind's), `provider` (the
status a provider answered). Octave puts `guatiao_mex: ` before the words.
A provider method answers a status by raising one:
`error('guatiao:BadValue', 'nobody to greet')`; any other error answers
`Internal` with its message.

## Values

`v = guatiao.Value(x)` builds a value from MATLAB data and owns its root;
`guatiao.Value()` holds absent; `guatiao.Value(x, 'Alloc', a)` builds in
allocator `a` (for example `guatiao.wiping_alloc()`). `v.close()` frees
it (a second close does nothing); `v.wipe()` overwrites every owned byte
in the tree and frees it, leaving it closed (refuses borrowed, lent or
revealed trees); the last reference going frees it too. `v.is_open()`.

```matlab
v = guatiao.Value(struct('host', '10.0.0.1', 'port', 5900, 'tags', {{'a', 'b'}}));
v.set('port', 5901);
tags = v.at('tags');
tags.push('c');
p = v.at('port');
p.data()               % 5901
v.keys()               % {'host', 'port', 'tags'}
v.close();
```

Methods of a value and of a view (`guatiao.Tree`):

| method | does |
| --- | --- |
| `at(sel)` | a view (`guatiao.Node`) of a map's entry (a key, or a position from 1) or a list's element (from 1); `[]` for a missing key; past the end raises `NotFound` |
| `data(...)` | the node as MATLAB data; `'Numbers'`: `'auto'`, `'text'`, `'double'`; `'Maps'`: `'auto'`, `'map'` |
| `tag()` | `'absent'`, `'null'`, `'bool'`, `'number'`, `'string'`, `'bytes'`, `'list'`, `'map'` |
| `length()` | entries of a map, elements of a list, 1 for any other value, 0 for null and absent |
| `keys()`, `has(key)` | a map's keys in insertion order (a cell row), whether it holds one |
| `isabsent()`, `isnull()` | |
| `is_sensitive()` | whether this node or anything beneath it lives in the wiping allocator (`disp` prints `[sensitive]`) |
| `reveal(fn)` | calls `fn(bytes)` with a read-only `guatiao.RevealedBytes` (`length()`, `at(idx)`, `bytes()`, `uint8()`, `char()`, `is_open()`) over a leaf, released on return or error; writes, `close()`, `wipe()` and lending raise `Busy` while active |
| `path()` | the node's path, intake grammar, positions from 0: `'agent[1].name'` |
| `set(sel, x)` | sets a map's entry (a new key goes last) or replaces a list's element, appending at length + 1 |
| `push(x, ...)`, `insert(at, x)` | appends to a list; inserts before position `at` (from 1) |
| `remove(sel)`, `clear()` | removes a key or element (nothing there is no error); empties a map or list |
| `merge(src)` | copies a map's entries in, replacing collisions |
| `copy('Alloc', a)` | a deep copy, a new `guatiao.Value` |

A view is a path walked again on every use, never a cached address; it
keeps its value alive. A view of a closed value raises `guatiao:Gone:closed`,
one whose node is gone `guatiao:NotFound`. What is added is built in the
allocator the container records. A failed write leaves the tree as it
was.

Octave cannot index the result of a package function call in place
(`guatiao.intake.at(v, 'a').data()` fails there): name the result first.
A method's result on a variable (`v.at('a').data()`) works in both.

## MATLAB data and values

| MATLAB | value |
| --- | --- |
| `[]` (an empty numeric or logical array) | null |
| `guatiao.Absent()` | absent; as a struct field or map entry, no entry |
| logical, double, single, `int8`..`uint64` scalar | boolean, number |
| a double | the shortest text that reads back as it; a whole number below 1e21 as the integer; NaN and infinities refused |
| `guatiao.Number('1.10')` | a number, its exact text (JSON's grammar) |
| `char` row (`''` included) | string; a character matrix is refused |
| `uint8` array | bytes |
| a numeric or logical vector, a cell vector | list; a matrix a list of rows |
| struct (1x1) | map, fields in order; a struct array a list of maps |
| `containers.Map` with `char` keys | map |
| a value or view | a deep copy |
| `guatiao.Date`, `TimeOfDay`, `DateTime`, `Timestamp`, `Span`, `Duration`; MATLAB's `datetime` and `duration`, `string` | their text forms; an exact length `[seconds, nanoseconds]` |
| an object with a `guatiao_value()` method | what it answers |
| any other object | a map of its public properties |

Function handles, sparse and complex arrays and arrays of more than two
dimensions are refused. Reading back: null is `[]`, absent
`guatiao.Absent`, a boolean `true`/`false`, a string a `char` row, bytes a
`uint8` row, a list a cell row, a map a struct when every key is a field
name (letters, digits, `_`, a letter first, at most 63) else a
`containers.Map` (which orders keys itself). A number, with `'Numbers'`
`'auto'`: an integer spelling a double, up to 2^53, past it an `int64` or
`uint64` that holds it, else a `guatiao.Number`; a fraction or exponent the
nearest double (a `guatiao.Number` when it overflows). `'text'` answers
every number as a `guatiao.Number`, `'double'` as the nearest double. Both
directions stop past 128 nested containers. Text crosses as UTF-8.

`guatiao.Number(text)`: `Text`, `double(n)`, `char(n)`, `==`.
`guatiao.Allocator.counting()`: an allocator counting live blocks
(`live()`, `zeroed()` (blocks given back holding only zero bytes: what a
wipe leaves), `records(node)`, `refuse(on)` refusing every allocation while
`on`), kept for the session. `guatiao.wiping_alloc()`: the core library's
wiping allocator (`records(node)` matches any wiping allocator).

## Configurations and their schemas

```matlab
C = guatiao.Config('host', guatiao.field('string', 'Doc', 'Where to listen.', 'minLength', 1), ...
                   'port', guatiao.field('integer', 'Default', 5900));
C.schema()                               % the JSON Schema, as MATLAB data
s = C.read(struct('host', 'h'))          % s.port == 5900
```

`guatiao.Config(name, spec, ..., 'Doc', text)`: names are MATLAB
identifiers; a spec is `guatiao.field(type, ...)` or a type alone.
`guatiao.field(type, 'Default', v, 'Doc', text, 'Nullable', tf, keyword,
value, ...)`: types `'string'`, `'integer'` (a whole number a double holds
exactly), `'number'`, `'boolean'`, `'bytes'`, `'list'`, `'map'`, `'any'`,
`'date'`, `'time'`, `'datetime'`, `'timestamp'`, `'span'`, `'duration'`,
or a nested `guatiao.Config`; any other option is a JSON Schema keyword
added as it is. `schema()`: an object, properties in order, undeclared keys
refused, a field required unless it has a default or is nullable.
`read(x)` (a value, a view or MATLAB data): a struct with every field,
defaults filled in, each read as its type (a date a `guatiao.Date`, a
duration a `guatiao.Duration`); keys it does not declare are ignored; a
refusal raises `guatiao:BadValue` naming the path (`at port: want an
integer, got string`).

`guatiao.validate(schema, value)`: `[]` when the JSON Schema accepts the
value, else the refusal as data (key, message, expected or known, and for
a refused value keyword, the JSON Schema keyword that refused, and limit,
its value in the schema), never quoting the value.

## Dates, times, instants, spans, exact lengths

The forms are text in a value, fixed at
<https://boriken-dev.github.io/guatiao/encodings/>; every text is read and
written by the library's own functions.

| class | form | built from |
| --- | --- | --- |
| `guatiao.Date` | `'2026-10-21'` | `(year, month, day)` or text |
| `guatiao.TimeOfDay` | `'13:45:00.5'`, to the nanosecond | `(hour, minute, second, nanosecond)` or text |
| `guatiao.DateTime` | `'2026-10-21T13:45:00.5'` | `(date, time)`, seven fields or text |
| `guatiao.Timestamp` | `'2026-10-21T13:45:00.5Z'`, read with any offset | `(seconds, nanoseconds)` since 1970 UTC, or text; `posix()` |
| `guatiao.Span` | `'P1DT2H'`, ISO 8601 or `'1h 30m'` | text, or `'Years'`..`'Nanoseconds'` name-value; `-s`, `==` unit by unit |
| `guatiao.Duration` | `[seconds, nanoseconds]`, never negative | `(seconds, nanoseconds)` or seconds; `seconds(d)` |

`char(x)` is the canonical text. `guatiao.time.parse(form, text)` (forms
`'date'`, `'time'`, `'datetime'`, `'timestamp'`, `'span'`),
`guatiao.time.normalize(form, text)`, `guatiao.time.add_span(x, span)` (a
`Date`, time units refused, or a `DateTime`; `x.add(span)` is the same),
`guatiao.time.read_length(x)` (an exact length in any of its three
spellings). Text a grammar refuses raises `guatiao:BadValue:unparsed`
naming the byte offset and what was expected, never quoting the text;
with two outputs `parse` and `normalize` answer `[]` and a problem struct
(`form`, `at`, `expected`) instead. Units and seconds past 2^53 are
refused.

## Values on the wire, and channels

`b = v.to_wire()` (a value or a view) is the node in the wire encoding, a
`uint8` row: a tag byte per node, LEB128 lengths, a number as its own
text, bytes as bytes, a map in its order, the same bytes in every
language. `guatiao.Value.from_wire(b, 'Alloc', a)` reads it back; bytes
that are not exactly one value raise `guatiao:BadValue:malformed`.

A channel announces a schema before its values, and a receiver checks
every value against it. A frame is `kind:u8 channel:LEB128 payload`; the
transport says where one ends.

```matlab
r = guatiao.wire.Receiver();
e = r.accept(guatiao.wire.announce(1, schema));   % e.kind 'schema', e.value its copy
e.value.close();
e = r.accept(guatiao.wire.send(1, struct('greeting', 'hi')));
x = e.value;                                       % the checked value
x.data()
x.close();
r.accept(guatiao.wire.close(1));                   % e.kind 'close', e.value []
r.close();
```

- `guatiao.wire.announce(channel, schema)`, `guatiao.wire.send(channel,
  value)` (a value, a view or MATLAB data) and `guatiao.wire.close(channel)`
  answer the frame, a `uint8` row. A channel is a whole number from 0, a
  `uint64` past 2^53.
- `r = guatiao.wire.Receiver('Alloc', a)`; `r.accept(frame)` answers
  `struct(kind, channel, value)`: `kind` `'schema'`, `'value'` or `'close'`,
  `channel` a `uint64`, `value` a `guatiao.Value` (the schema's copy or the
  checked value; close it) or `[]`. `r.close()` (a second does nothing),
  `r.is_open()`; the last reference going frees it too.
- A refusal raises `guatiao:BadValue:malformed` (bytes that are not a
  frame), `guatiao:NotFound:noSchema`, `guatiao:WrongKind:notASchema` or
  `guatiao:BadValue:invalid` (a value its schema refuses), its message the
  library's words; with two outputs, `[e, problem] = r.accept(frame)`
  answers `e = []` and `problem` = struct(`refusal`, `status`, `channel`,
  `kind` (the frame's kind byte), `at` (the byte of the frame, for
  `malformed`), `key`, `expected`, `known`, `keyword` and `limit` (for
  `invalid`: the JSON Schema keyword that refused, `''` where none did,
  and its value in the schema, `[]` where it has none), `message`).
  A refusal changes nothing the receiver keeps and quotes nothing it was
  given.

## Secrets

`w = guatiao.wiping_alloc()` returns the core library's wiping allocator;
memory freed there is overwritten before release. A wiping allocator is
recognised by the `GUATIAO_ALLOC_WIPES` bit (1) of `guatiao_alloc.flags`,
which every copy of the library reads; the allocators this package builds
set `flags` to 0. Trees built with
`'Alloc', w` (in `guatiao.Value`, `Tree.copy`, `guatiao.Value.from_wire`,
`guatiao.wire.Receiver`, `guatiao.redact`, `guatiao.serde.parse`) report
`v.is_sensitive()` as true (including an ancestor whose descendant lives
there), `disp` shows `[sensitive]`, and `Tree.copy()` keeps sensitive
subtrees there. `v.reveal(fn)` exposes a string, number or bytes leaf's
bytes to `fn(bytes)` as a `guatiao.RevealedBytes` view (`length()`,
`at(idx)`, `bytes()`, `uint8()`, `char()`, `is_open()`) valid only until
`fn` returns or errors, blocking `close()`, `wipe()`, writes and lending
with `guatiao:Busy` while active; `length()` copies nothing and `at(idx)`
one byte, while `bytes()`, `uint8()` and `char()` (and any `char` a secret
was made from) leave arrays in M that cannot be wiped from M code; the
gateway's UTF-8 scratch copy of text it converts is overwritten on release.
A `guatiao.Value` a provider answers to a sensitive slot is copied, so
the original stays in its own allocator: build it in `wiping_alloc` or answer
with M data. `Value.wipe()` overwrites every
owned byte in any allocator and frees the tree, leaving it closed.

A sensitive slot's refusal is wiped unread: the error keeps the status and
its message is `[sensitive]` (an answer the slot wrote first is wiped too).
Text, bytes, value, map and list arguments built from MATLAB data for a
sensitive slot are built in the wiping allocator; a held `guatiao.Value` is
passed as it is. An M provider's refusal of a sensitive slot is built in the
wiping allocator.

`guatiao.redact(schema, value, placeholder, 'Alloc', a)`: a new
`guatiao.Value` with every field the schema marks (`x-sensitive` or
`writeOnly`) replaced by `placeholder` (default `'[redacted]'`) at any
depth, and whatever the schema does not describe hidden too. Local
`$ref`s are followed. `WrongKind` for a schema that is not a map.

`[v, refused] = guatiao.unredact(schema, submitted, stored, placeholder,
'Alloc', a)`: a new `guatiao.Value`, `submitted` (what a form returned from a
`guatiao.redact`ed `stored`) with every secret position holding `placeholder`
(default `'[redacted]'`) replaced by the value at the same position in
`stored`. A retyped secret is kept, and a value not at a secret position is
kept as submitted. Redacting then unredacting an unchanged form returns
`stored`. Positions pair by key and the arm a variant selects, and a list's
elements by the field marked `x-identity`. With no such field they pair by
content: an element as redaction shows it, so no secret counts, an undeclared
key not counting, and a declared key left out, null or empty, or holding its
default being one and the same. A content one element of each list has pairs
them wherever they stand; one several have pairs each with its own place, only
when those places are the same in both lists, not counting an added one that
holds no placeholder; then one element left over on each side, at one place,
pairs. Anything else pairs with nothing and is refused: two entries edited in
one call, or one moved and edited.

**A schema with no `x-destination` protects nothing**: whoever may submit
the form changes the host beside a password and receives it. Mark what
decides who receives a secret:

| keyword | on |
| --- | --- |
| `x-destination: true` | a host, port, address or certificate authority: any change counts |
| `x-destination: "origin"` | a `format: "uri"` field: only a change of scheme, user, host or port counts |
| `x-identity: true` | the field of a list's element that names it |
| `x-secret-name: true` | the name of a secret kept elsewhere |

A placeholder bound by a destination that changed, appeared or was taken
out, or with nothing stored for it, raises `guatiao:BadValue:secrets`, its
message naming **every** secret to type again and never a value. With two
outputs it answers `[]` and `refused` instead: a struct array in the
document's order, `key` (`'relays[0].key'`; the paths are guatiao's own,
indexes from 0) and `by` (`'relays[0].url'`, `[]` where nothing is stored);
empty when nothing was refused.

`guatiao.destinations_changed(schema, submitted, stored, placeholder)`: the
same struct array, refusing nothing: every secret a changed destination
binds, typed new or left alone, each `x-secret-name` bound or changed, and
each placeholder nothing is stored for. Ask it when some people may keep a
secret on a change, or when secrets are kept apart from the settings. When a
form can change the provider its settings belong to, refuse every
placeholder yourself. The rule: `docs/encodings.md`.

`guatiao.secret_places(schema, value)`: where the secrets stand, every place
`guatiao.redact` replaces, as a struct array in the document's order: `key`
(the path, `'relays[0].key'`, indexes from 0, `''` for the whole value) and
`declared`, whether the schema marks a secret there (`false` where nothing
describes the value: an undeclared key, a value no arm takes, a container
where a scalar is named; the host may decide it by a rule of its own). A null
is a place, and a secret holding a map or a list is one. No value is in it.
For a host that keeps secrets apart from its settings, taking each out when
they are saved. `guatiao:WrongKind` for a schema that is not a map. Local
`$ref`s are followed.

## Serde: JSON, TOML, YAML

`[v, problem] = guatiao.serde.parse(text, format, 'ReadDataUris', tf,
'Alloc', a)`: a `guatiao.Value`; the format `'json'` (default), `'toml'`
or `'yaml'` (TOML and YAML need a `guatiao_serde` built with them). A
document that does not parse raises `guatiao:BadValue:parse`, its message
naming the line and column (from 1, the column in characters), never
quoting the text; with two outputs it answers `[]` and `problem` =
struct(format, line, column, reason). `guatiao.serde.emit(x, format,
'Pretty', tf, 'Bytes', how)`: text from a value, a view or MATLAB data;
`how` is `'data_uri'` (default), `'base64'`, `'array'` or `'refuse'`.
TOML writes only a map, and no null. A number keeps its exact text.

`[x, problem] = guatiao.serde.data(text, format, 'ReadDataUris', tf,
'Numbers', n, 'Maps', m)`: the MATLAB data `parse(text).data('Numbers', n,
'Maps', m)` answers, with no value built (the document crosses once, as
wire bytes read in the gateway); the same `guatiao:BadValue:parse`, and
with two outputs `problem` is `[]` when it parsed. MATLAB data given to
`emit` is written the same way, as wire bytes in the gateway with no
value built, and refused as `guatiao.Value` refuses it. Either is faster
than the value for a document with structure; a single string of
megabytes is faster through the value.

## Intake

```matlab
guatiao.intake.check(schema, form)              % [] or the error as data
guatiao.intake.layout(schema, form)             % a cell of sections
guatiao.intake.is_visible(schema, form, 'key', values)
guatiao.intake.provider_form_key()   % 'form': a provider's form in reg.provider_meta(key)
guatiao.intake.at(value, 'agent[1].name')       % a view, a copy, or []
guatiao.intake.for_schema(schema)               % a guatiao.Value
guatiao.intake.provider_form(schema, meta)      % a guatiao.Value, or []: a provider's own form over the one its schema implies; either argument may be []
guatiao.intake.form_for(form, schema, 'path')   % a guatiao.Value, or []
guatiao.intake.resolve(schema, 'auth.password') % a view, a copy, or []
guatiao.intake.flat_keys(schema, 'auth')        % a cell of text
guatiao.intake.flatten(schema, 'auth', value)   % a containers.Map of flat key to text
guatiao.intake.unflatten(schema, 'auth', store) % a guatiao.Value, or []
```

Every argument is a value, a view or MATLAB data. `at` and `resolve`
answer a view of the argument's own node when it is a value or view, and
a copy when it is MATLAB data. `flatten` writes one entry per leaf as its field spells it (bytes as base64, an open value as JSON, an empty list `[]`, an empty object `{}`), and `unflatten` reads each leaf typed by its field (an integer is a number, not text); see `docs/encodings.md`, "A value in a flat store". `unflatten`'s store is a `containers.Map`
or a struct of text; `[]` means nothing stored, or a key that does not
apply.

## Registry

```matlab
reg = guatiao.Registry('my-host', '1.0');
reg.scan_dir('/path/to/plugins', 'kind=greeter');
reg.providers('greeter')                         % a cell of structs, best first
g = reg.bind('acme_hello', 'greeterkind.Greeter');   % a remote (see Kinds)
inst = reg.create('acme_shouter', struct('prefix', 'hey'));
s = inst.bind('greeterkind.Greeter');
inst.close(); reg.close();
```

`guatiao.Registry(id, version, 'Alloc', a)`; every answer that is data is
plain MATLAB data, already freed. `close()` (the libraries it loaded stay
mapped; the last reference going closes it too), `is_open()`. Methods:
`load_file(path)`, `register_entry(name, entry)` (an entry function's
address, `uint64`), `register_library(lib)` (see Providers), `scan_dir(dir,
rules, descending)` and `scan_path(spec, rules, descending)` (`rules`: one
`[!]KEY=VALUE` per line, matched against what a library declares before
it is mapped), `libraries()`, `providers(kind)`, `available(kind)`,
`why_not(kind)`, `provider(key)`, `best(kind)`, `provider_available(key)`
(struct(available, reason)), `keyed_by(template)` /
`libraries_keyed_by(template)` (`%id` by default; `%name`, `%library`,
`%version`, `%source`), `set_priority(id, p)` / `priority(id)`,
`set_import_search('path')` / `import_search()` (where Windows finds what
a file the registry opens imports: `'library'`, the default, looks beside
the file, beside the host's executable and in the system directory,
`'path'` also in the current directory and on `PATH`, as a host adding a
Python bridge needs; unix ignores it),
`set_verify(check, 'Placement', 'held', 'Allow', {}, 'Dir', '')` (verified
loading: every file the registry opens from now on is shown to `check(file)`,
`file` a struct of `role` (`'library'`, `'source'`, `'import'`, `'file'`),
`path`, `data` (the exact bytes, a `uint8` row), `sha256` (a `uint8` row) and
`digest` (`'sha256:'` and its hex); only a logical scalar `true` accepts;
an error (`guatiao:<Status>` keeping its status) or any other answer (`false`,
`1`, `[]`, a function with no output) refuses, the words naming the answer,
and nothing of the file is mapped or run. The check is bound to the
interpreter's thread: a file read on another thread (a library in a script
language is read on its source's own thread) is refused with "own thread"
before the check is called, so such a library cannot load under a check; a
check calling its own registry is answered `guatiao:Busy`. `'held'` maps the file itself, held; `'copy'` maps a copy kept in
`Dir`; `Allow` is a cell of `'unheld'`, `'shared_copy_dir'`,
`'copy_by_path'`, `'changed_declaration'`. A load's answer has `failed` and
`digest` when refused and `loaded.verified` (`digest`, `allowances`, `copy`)
when accepted; `set_verify([])` stops checking; a bad setting raises
`guatiao:BadValue`, and the held handle is dropped when the core releases the
setting), `provider_table(key,
kind)` (struct(table, size, ctx), addresses as `uint64`, `table` `[]` for
none; no `kind` for a single table), `provider_config(key)` (a copy of the
schema, a `guatiao.Value`, or `[]`), `catalog()` (every provider of every loaded library, best first, for a
settings screen, with none built: a cell of structs holding what
`providers()` does plus `available` (asked now) and `reason`, `config`
and `meta` when it declares them, `library_key`, `library_version`,
and `digest` (`'sha256:'` and the hex of the file its library was
mapped from, while it is still that file) or `digest_error` saying why
not; the first call reads each library file in full;
`guatiao.intake.provider_form(entry.config, entry.meta)` answers the
form to show an entry with), `provider_meta(key)` (what the
provider declared beyond its schema, its notices or its form under
`guatiao.intake.provider_form_key()`: a copy outliving the library, or
`[]`; `guatiao:NotFound` for an unknown key), `host()` (the
`guatiao_host_info *`).

`create(key, config)` checks the configuration against the provider's
schema first (`BadValue` naming the field), then answers a
`guatiao.Instance`: `close()` reaches the provider that built it even
after a retire or a refresh loaded a new build under the key; `bind(cls)`,
`is_open()`, `Key`. The last reference going closes it.

`retire(key)` takes a library out and leaves it mapped until nothing uses
it; `collect()` closes every retired library whose own `unload` agrees and
answers their keys, as does the next load, retire or unload.
`unload(key, unchecked)` unmaps when the library agrees: `Busy` while
something it handed out lives, `Unsupported` with no `unload` function,
`WrongKind` for a library linked rather than mapped, `NotFound` for none.
Both take the LIBRARY key (`%id` by default).

**Sources**: `add_source_file(path, config)` maps a file exporting
`guatiao_source` (a bridge to another language) and adds the source it
answers, refusing a configuration that does not fit the file's declared
settings with `BadValue` before anything is mapped;
`source_file_settings(path)` answers that settings schema as MATLAB data
without mapping the file (`NotFound` unreadable, `WrongKind` not a
source), the registry's `import_dirs` property added;
`watch_dir(dir, rules)` watches a folder; `refresh()` makes the
registry agree with every source: struct(loaded, retired, skipped,
refused), and `notes` (a cell of struct(source, subject, text, detail))
only when a source said something worth showing that is neither, each
note the first refresh its source answers it (`isfield(r, 'notes')`; the
remote source names its TLS settings that differ from modern there, `detail`
struct(setting, value, modern)). Nothing refreshes on its own.

## Kinds: calling a table, serving one

A kind is a `classdef` in the kind author's package. A kind with a
description (the `<crate>.kinds.json` a kind crate commits, or one another
language wrote) is never declared by hand:

```matlab
guatiao.write_kinds('../include/greeter_kind.kinds.json', '+greeterkind')
guatiao.write_kinds(doc, '+greeterkind', 'Check', true)   % guatiao:Stale when not current
```

writes one `<Kind>.m` per kind into the package folder (commit them):
the class below, named in PascalCase (`session_backend` is
`SessionBackend`), the description's docs as its help, an object kind a
slot names given by the folder's package (`+a/+b` is `a.b`). It reads the
document with `jsondecode`; a document it cannot write a class from
(an object kind not in it, a slot named like a method of
`guatiao.Kind` or named `header`, an object on a slot that is not
fallible, a kind with no slot, two arguments of one name, an unknown type) raises `guatiao:BadValue` naming the
slot. M declares no kind that grew: a kind giving `generations`, or a
slot giving `since`, raises `guatiao:Unsupported` ("the kind shelf grew:
its description gives `since` or `generations`, which M does not read, so
M declares no kind that grew") and nothing is written; a kind class whose
`<Class>Kind` says so is refused the same way where it is first used. A kind with no description is written by hand, the same way:

```matlab
classdef Greeter < guatiao.Kind
  properties (Constant, Hidden)
    GreeterKind = guatiao.Kind.describe('greeter', 2032737757, ...
      guatiao.slot('greet', {'name', 'string'}, 'Returns', 'map', 'Required', true, 'Fallible', true), ...
      guatiao.slot('shout', {'name', 'string'}, 'Returns', 'string'), ...
      guatiao.slot('start', {'listener', guatiao.taken('greeterkind.Listener')}, ...
                   'Returns', 'greeterkind.Conversation', 'Fallible', true))
  end
  methods
    function out = greet(self, name), out = self.call('greet', name); end
    function out = shout(self, name), out = self.call('shout', name); end
    function out = start(self, listener), out = self.call('start', listener); end
  end
end
```

The description is a `Constant` property named `<Class>Kind` (two kinds
a provider inherits must not share a property name).
`guatiao.Kind.describe(name, floor_hash, slot, ..., 'Object', tf)`: the C
name, the floor hash the header defines, a `guatiao.slot` per slot in the
header's order (required and optional in any order); an object kind's
remote ends with `destroy()`, and a slot may be named `close`. `guatiao.slot(name, {argname, shape, ...}, 'Returns',
shape, 'Required', tf, 'Fallible', tf, 'Sensitive', tf)`. Each slot has a method calling
`self.call(slotname, args...)`. `describe` refuses, as the kind attribute
and the library's reader do, no slot at all, two arguments of one slot
with one name, a slot named `header`, `guatiao.lent('bytes')` on a kind that is not
an object kind, and an object passed or answered on a slot that is not
`'Fallible'` (`guatiao:BadValue` naming the slot).

| shape | C | the caller passes | the provider receives / returns |
| --- | --- | --- | --- |
| `'string'` | `guatiao_str` | `char` | `char` (UTF-8) |
| `'bytes'` | `guatiao_bytes` | `uint8` | `uint8` (a copy) |
| `guatiao.lent('bytes')` | `guatiao_bytes_mut` | a `guatiao.Buffer(n)`, written in place | a `guatiao.Buffer` (`Data`), copied back when the method returns |
| `'bool'`, `'int8'`..`'uint64'`, `'float'`, `'double'`, `'size'`, `'intptr'` | the C scalar | a number or logical that fits (`int64`/`uint64` exactly) | a double, or `int64`/`uint64` past 2^53; logical for `bool` |
| `'value'`, `'map'`, `'list'` | `const guatiao_value *` / `map *` / `list *` | a value, a view or MATLAB data (`[]` is a null value) | a read-only `guatiao.Value`, valid for the call; a null pointer refuses the call (null argument), as it does for a lent tree |
| `guatiao.nullable('value')` (`nullable` in a description) | `const guatiao_value *`, which may be null | `[]` (a null pointer), or what `'value'` takes; a null value is `guatiao.Value([])` | a read-only `guatiao.Value`, or `[]` for a null pointer |
| `guatiao.lent('value'/'map'/'list')` | the same without `const`, lent | a value or view, changed in place | a writable `guatiao.Value`, valid for the call; what is added is built in the allocator the tree records, and what a callee built elsewhere, or wrote over it, is moved, once the call returns, into the allocator the tree recorded when it was lent; a refused move is the call's error (the slot's own refusal first), and so is a key the callee wrote into a lent map that is not UTF-8, removed and freed (bad value), what it answered freed |
| `guatiao.taken('value'/'map'/'list')` | the same, handed over | a value (moved: it holds absent afterwards), a view (copied) or MATLAB data | a `guatiao.Value` the method owns, moved into this binding's allocator on arrival (copied only where the caller built it elsewhere), so it may be kept past the caller's library; a null one refuses the call, and each is taken, and freed, even when another argument refuses it |
| answer `'value'`, `'map'`, `'list'` | `guatiao_value/map/list *out` | a `guatiao.Value`, moved into this binding's allocator (or the wiping allocator when `'Sensitive', true`) on arrival | MATLAB data or a value, built in the allocator the carrier names (`[]`, `{}` and `struct()` the empty container; wiping when `'Sensitive', true`) |
| answer `'string'` | `guatiao_string *out` | `char` (or a `guatiao.Value` in the wiping allocator when `'Sensitive', true`) | `char` (or a `guatiao.Value` holding text; built in wiping allocator when `'Sensitive', true`) |
| answer scalar | `T *out` | a number or logical | a number or logical |
| no answer | | `[]` | ignored |
| `guatiao.taken(K)` (object kind class) | `guatiao_object` | an object of class `K` (a subclass implementing it) or a remote of `K` this side owns (handed over) | a remote of `K`, owned: `destroy()` ends it |
| `guatiao.lent(K)` | `const guatiao_object *` | the same, or any remote of `K` | a remote of `K`, valid for the call |
| answer `K` | `guatiao_object *out` | a remote of `K`, owned | an object of class `K`, or a remote it owns |

**A remote** is an instance of the kind's class bound to a table
(`Registry.bind`, `Instance.bind`, an object a slot answers): its methods
call the slots. `has_slot(name)` says whether its table fills a slot (a
provider may leave an optional one null, and calling it raises
`Unsupported`); `is_bound()`; `destroy()`. A refusal raises
`guatiao:<Status>:provider` with the provider's words. A table smaller
than the kind's or with another floor hash is
refused (`guatiao:WrongKind:floor`). A remote from `Registry.bind` is valid
while the registry is open and the library loaded (`guatiao:Gone:closed`
once the registry is closed); one from `Instance.bind` until the instance
is closed. An object remote this side owns is destroyed by `destroy()` or
when its last reference goes. Arguments a call refuses before it reaches
the table (a wrong shape) leave everything as it was.

**An M object as an object of a kind**: an instance of a class inheriting
the object kind's class and overriding its methods. Its table is built
once per kind and class (a slot for each method the class overrides, null
for the rest) and kept for the session. What C holds of it is a ctx
shaped like an address (`65536 + 16 * id`, never reused), so a call naming
one released answers `Gone`. It is held until its holder destroys it, when
its class's own `destroy()` runs if it defines one, or until the call
returns (lent).

`guatiao.serving(fn)` runs `fn` inside a call into guatiao: C code of your
own (a MEX file, a library called through `calllib`) that calls a slot an
M object serves needs it (see Threads).

## Providers written in M

```matlab
classdef Hello < greeterkind.Greeter & greeterkind.Counter
  properties (Constant, Hidden)
    Provider = guatiao.provider('DisplayName', 'Hello, in M')
  end
  properties
    asked = 0
  end
  methods
    function out = greet(self, name)
      if isempty(name), error('guatiao:BadValue', 'nobody to greet'); end
      out = struct('greeting', ['hello, ' name]);
    end
    function n = count(self)
      self.asked = self.asked + 1; n = self.asked;
    end
  end
end

reg.register_library(guatiao.library_of('mypackage'));
```

**A provider** is a handle class inheriting the kinds it serves and
overriding their methods, declared by a `Constant` `Provider` property:
`guatiao.provider('Serves', classes, 'Name', n, 'Id', id, 'DisplayName',
d, 'Version', v, 'Meta', struct, 'Config', guatiao.Config, 'ConfigSchema',
data, 'Make', fn, 'Default', tf, 'Available', fn)`. `Serves` defaults to
the kinds it inherits; `Name` to its class name in snake case; `Id` to
`<library id>_<name>`. With `Config`, each configuration the host checked
against `Config.schema()` builds an instance through the class's
constructor with `Config.read(config)` (a struct); with `ConfigSchema`,
with the configuration as plain data; `Make(config)` replaces the
constructor. With neither, its constructor with no arguments builds its
one instance (`Default`), when the library's descriptor is built.
`Available` answers `[]` when the provider can run here and why not
otherwise, asked every time a host asks. A required slot the class does not
override (its defining class is still the kind's), an object kind among
`Serves`, or two providers sharing an id is refused when the library is
made. A method raising `guatiao:<Status>` answers that status and its
words; any other error answers `Internal`. An instance (or its one
instance) whose class defines `destroy()` is destroyed when its host
destroys it.

**A library**: `guatiao.library_of(where, 'Id', id, 'Version', v, 'Meta',
struct, 'Providers', classes)`, `where` a folder, an installed Octave
package's name, or a namespace (`+folder`) on the path. Id, version and
meta from the folder's `DESCRIPTION` (Octave's package format;
`packinfo/DESCRIPTION` once installed): `Name`, `Version`, `Title` as
`summary`, `Description`, `Author` as `authors`, `Maintainer`, `License`,
`Url` as `urls.homepage`; without one, `Contents.m`'s `% Version x.y.z`
line or an installed MATLAB toolbox's version. `COPYING`, `LICENSE`,
`LICENCE`, `NOTICE` (and `.md`, `.txt`) become `meta.notices`
(component, text, format). Providers: the classes in its namespaces
carrying a `Provider` constant, in name order. Built once per folder and
session. `guatiao.Library(id, version, providers, 'Meta', m)` is the
primitive (providers: class names, or `guatiao.provider` specs with
`Class` set). A library has `Id`, `Version`, `Providers`, `ProviderIds`,
`Meta`, `entry()`, `live_instances()`, `close()` (lets go of each
provider's one instance; a host asking for the descriptor afterwards is
declined). Its descriptor is built on first use and kept for the
session, its `unload` answering `Busy` while an instance lives.
`Registry.register_library(lib)` files it under its id: linked, not
mapped, so `unload` answers `WrongKind` and `retire` takes it out.

A host in this session, written in any language, calls an M provider
through the same table it calls one written in Rust or C. A library file
written in M that a foreign process's scan loads would need MATLAB or
Octave embedded in it; the package offers none.

## Threads

M code runs only on the interpreter's thread, and so does everything in
this package.

**A slot an M object serves runs only on the interpreter's thread, while a
call into guatiao is in progress there**: a host's own call (a remote's
method, a registry call) or a library calling back during one, or code run
by `guatiao.serving`. The method runs under `mexCallMATLABWithTrap`, so an
error never unwinds through the C frames between the library and the
interpreter. Called from any other thread, or with no call into guatiao in
progress, it touches no interpreter object and answers at once:
`Unsupported`, with "M code runs only on the interpreter's thread, inside
a call into guatiao" in the `guatiao_provider_error` when the slot has one;
a provider's `available` answers false with that reason; `create` answers
`Unsupported`; a `destroy` is queued and done at the gateway's next call;
a library's `unload` and entry answer from C alone. Nothing waits, so
nothing deadlocks.

An interrupt (Ctrl-C) or running out of memory while an M provider serves
a call reaches the interpreter's own error handling, not the trap: avoid
interrupting a host while a foreign caller is calling M.

## Octave and MATLAB

- Octave 11 warns "method delete: conflicting definitions" when an object
  of a class with two handle superclasses (a provider serving two kinds) is
  deleted; a `delete` method in that class silences it.
- Octave's `mexCallMATLABWithTrap` drops an error's message; the package
  catches errors itself first, so a provider's words cross in both.
- Typed property declarations (`x char = ''`) are a syntax error in
  Octave: configurations are `guatiao.Config` field lists.
