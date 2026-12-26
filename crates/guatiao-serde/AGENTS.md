# guatiao-serde — shipped API header

serde for guatiao values. One `Serialize` and one `DeserializeSeed`, so
every serde data format can carry a value; bridges between serde and
guatiao's own visitor (`value::visit`), so a derived type goes to any
format and back with no tree; and `adapt`, so any serde type can be a
field of a derived type.

Depends on `guatiao` and `serde`; each format is a feature that adds its
parser (`json` is on by default and adds `serde_json`). The formats in
`[dev-dependencies]` are there to test against and are not a position on
which format you should use.

| Flag | Adds | Needed for | Default |
| --- | --- | --- | --- |
| `json` | `serde_json` (with `raw_value`) | `text::json` | yes |
| `exact-numbers` | `json` and `serde_json/arbitrary_precision` | reading a JSON number as its own text | no |
| `toml` | `toml` (with `preserve_order`) | `text::toml` | no |
| `yaml` | `serde-saphyr` | `text::yaml` | no |
| `anycfg` | `anycfg` (git dependency, rev pinned, until published) | `anycfg::register` | no |
| `c-header` | `cbindgen` | regenerating `include/guatiao_serde.h` | no |

**`exact-numbers` is not additive for the rest of your build.** Cargo
unifies `serde_json`'s features, so with it on every crate using
`serde_json` sees `arbitrary_precision`, and `#[serde(untagged)]` and
`#[serde(flatten)]` numbers there stop deserialising. A library crate
should leave it off; a binary, or a C library built with
`--all-features`, may turn it on.

**`toml` turns on `toml/preserve_order` for the whole build**, so a table
reads in document order. Unified like any feature, it makes every other
crate's `toml::Table` keep insertion order instead of sorting its keys:
iteration and the text `toml` writes follow that order, and `indexmap` is
built. Lookups by key are unaffected.

## The whole surface

```rust
// writing (src/ser.rs)
impl From<&Value> for Serializable<'_>               // default presentation
Serializable::new(&Value, Presentation) -> Serializable<'_>
Serializable::value() -> &Value  /  .presentation() -> Presentation
impl Serialize for Serializable<'_>

// reading (src/de.rs)
ValueSeed::new(Alloc) -> ValueSeed                   // default presentation
ValueSeed::with(Alloc, Presentation) -> ValueSeed
impl DeserializeSeed<'de> for ValueSeed              // ::Value = Value
from_serde<D: Deserializer>(D) -> Result<Value, D::Error>   // crate allocator

// policy
Presentation::new() -> Presentation                  // const, as is every method
  .bytes(Bytes) / .numbers(Numbers) / .reading_data_uris() / .wiping() -> Presentation
  .bytes_as() -> Bytes  /  .numbers_as() -> Numbers  /  .reads_data_uris() / .wipes() -> bool
enum Bytes { DataUri (default), Base64, Array, Refuse }     // #[non_exhaustive]
  Bytes::read_data_uris(self) -> bool                // const; see the gotchas
enum Numbers { Native (default), RawText }                  // #[non_exhaustive]

// the encoding the spellings are built on
base64(&[u8]) -> String        from_base64(&str) -> Option<Vec<u8>>
data_uri(&[u8]) -> String      from_data_uri(&str) -> Option<Vec<u8>>

// any serde type as a field (src/adapt.rs), no feature needed
adapt::to_value_in<T: Serialize + ?Sized>(&T, Alloc) -> Result<Value, ValueError>
adapt::from_value<T: DeserializeOwned>(&Value) -> Result<T, MapError>
adapt::any::{to_value_in, from_value, kind}      // #[map(with = ..)]: `{}`
adapt::object::{to_value_in, from_value, kind}   // #[map(with = ..)]: an open object
struct Serde<T, S = Value>(pub T, _)             // re-exported at the root
  Serde::new(T) / From<T> / .into_inner() / Deref, DerefMut / .0
  impl ToValue (T: Serialize), FromValue (T: DeserializeOwned), Schema (S: Schema; S's kind)
  impl Walk (T: Serialize), FromWalk (T: DeserializeOwned)   // no tree: through T's own impls
  impl Debug, Clone, PartialEq, Eq, Default on T alone

// a guatiao value as a field of a serde type (src/carried.rs), no feature needed
struct SerdeValue(Value)                         // re-exported at the root
  SerdeValue::new(Value) / From<Value> / .into_inner() / AsRef<Value>, Deref, DerefMut
  SerdeValue::read::<T: FromValue>(&self) -> Result<T, MapError>   // error names the member
  impl Serialize, Deserialize                    // a fixed presentation, see below
  impl Debug, Clone, PartialEq, Eq, Default

// the bridges to the visitor (src/bridge/), no feature needed
struct Walked<'a, T: ?Sized>                       // impl Serialize for T: Walk
  Walked::new(&T, Presentation) / From<&T>        // any walk, written by any serde format
from_deserializer<T: FromWalk, D: Deserializer>(D, Presentation)
    -> Result<T, BridgeError<D::Error, MapError>>   // any format, read into a FromWalk type
deserialize_into<D: Deserializer, S: Sink + ?Sized>(D, &mut S, Presentation)
    -> Result<(), BridgeError<D::Error, S::Error>>  // a document's events, into any sink
enum BridgeError<F, R> { Format(F), Refused(R) }    // the format's refusal, or guatiao's

// the formats: `pub mod text`, one module per feature; `Error` is re-exported
enum Error { Format { format, detail },              // a writer refused a value
             Syntax { format, position: Option<Position>, detail },  // not a document
             Unsupported { format, detail },         // #[non_exhaustive]
             Refused { format, error: MapError },    // the type read into refused it
             Alloc { format, error: ValueError } }   // the allocator refused the document
struct Position { line: usize, column: usize }       // both from 1; a column counts chars
  Error::format() -> &'static str                    // which format refused
  Error::position() -> Option<Position>              // where a parser stopped, if it said
text::json::{NAME, to_string, to_string_pretty, from_str}   // feature `json`
text::toml::{NAME, to_string, from_str}                     // feature `toml`
text::yaml::{NAME, to_string, from_str}                     // feature `yaml`
// each: to_string(&Value, Presentation) -> Result<String, Error>
//       to_text(&Value, Presentation, Alloc) -> Result<Text, Error>   // json: to_text_pretty too
//       from_str(&str, Alloc, Presentation) -> Result<Value, Error>
// and, with no tree:
//       to_string_of(&impl Walk, Presentation) -> Result<String, Error>   // json: _pretty_of too
//       to_text_of(&impl Walk, Presentation, Alloc) -> Result<Text, Error>   // json: _pretty_of too
//       from_str_as::<T: FromWalk>(&str, Presentation) -> Result<T, Error>
//       visit_str<S: Sink>(&str, &mut S, Presentation) -> Result<(), BridgeError<Error, S::Error>>
```

```rust
// feature `anycfg` (src/anycfg.rs): the formats above, as codecs in the caller's anycfg
anycfg::register(&mut anycfg::Formats<Value>, Presentation) -> Result<(), ::anycfg::Error>
```

`register` adds `toml` (`["toml"]`), `json` (`["json"]`) and `yaml`
(`["yaml", "yml"]`), each only when its feature is on, as readers and
writers over a `Value` (read into the Rust allocator under the given
`Presentation`; JSON is written pretty, ending in a newline). A format the
build lacks is not registered and anycfg refuses a document naming it. The
caller owns every rule: other extensions, `register_auto(["cfg"], ..)` for a
first line `#!json`, `register_marker`, `set_default`, `Options` limits. A
failure carries the parser's line, its column when it gave one and its
words, never an excerpt of the document and never the format's name (anycfg
adds that); a repeated key reads `duplicate key` in every format; a value a
format cannot write is `the value has no <format> form`, never quoted.
Registering a name or extension twice is anycfg's `InvalidRegistration`.

The `_of`/`_as` forms write and read the same text and the same value as
the tree forms (`to_string(&x.to_value()?)`, `T::from_value(&from_str(..)?)`),
and refuse with the same `MapError` as `Error::Refused`; reading names
the first refusal in the document's order. A document nested past
`MAX_DEPTH` is refused either way. A serde type's tuple or struct
variant is collected into a small value before it is walked (serde hands
its fields one call at a time; a visitor takes a map entry whole).

`text::json` is the one thing that sets `Numbers::RawText`; `text::toml`
refuses a value that is not a map, because a TOML document is a table.

**A secret.** `to_text*` build the document as a `Text` through `alloc`.
Into `Alloc::wiping()` (or under `Presentation::wiping()`, which the C
emitters set for a tree `is_sensitive()`) the document is written into a
block of exactly its length and that block overwritten, so the `Text` is the
one copy: JSON through `serde_json`, TOML and YAML by this crate (their
format crates keep intermediate strings it cannot reach), so a TOML document
is `key = value` lines holding inline tables (`a = { b = 1 }`) and a YAML one
is flow style (`{"a": 1}`); each reads back as the same value. Readers
building through the wiping allocator (or told `wiping()`) overwrite the
owned strings, keys and decoded bytes they hold, and the keys they track to
refuse a repeat. What a format crate keeps while parsing is its own: a
string with an escape in it is unescaped in a buffer `serde_json`, `toml` and
`serde-saphyr` free unwiped; a string with none is read from the document in
place.

## From C (`include/guatiao_serde.h`)

`pub mod exports`, always compiled — a surface that appears only when
somebody remembers a flag is one a C caller cannot rely on.

```c
guatiao_status guatiao_json_parse       (guatiao_str text, uint32_t how,
                                         const guatiao_alloc *alloc, guatiao_value *out);
guatiao_status guatiao_json_emit        (const guatiao_value *value, uint32_t how,
                                         const guatiao_alloc *alloc, guatiao_value *out);
guatiao_status guatiao_json_emit_pretty (/* as _json_emit  */);
guatiao_status guatiao_toml_parse       (/* as _json_parse */);   // GUATIAO_SERDE_TOML
guatiao_status guatiao_toml_emit        (/* as _json_emit  */);   // GUATIAO_SERDE_TOML
guatiao_status guatiao_yaml_parse       (/* as _json_parse */);   // GUATIAO_SERDE_YAML
guatiao_status guatiao_yaml_emit        (/* as _json_emit  */);   // GUATIAO_SERDE_YAML

/* where a parse stopped: the same call with one more pointer, which may be NULL */
guatiao_status guatiao_json_parse_ex    (guatiao_str text, uint32_t how, const guatiao_alloc *alloc,
                                         guatiao_value *out, guatiao_parse_error *out_error);
guatiao_status guatiao_toml_parse_ex    (/* as _json_parse_ex */);   // GUATIAO_SERDE_TOML
guatiao_status guatiao_yaml_parse_ex    (/* as _json_parse_ex */);   // GUATIAO_SERDE_YAML
typedef struct guatiao_parse_error {
  uint32_t format;          /* GUATIAO_FORMAT_JSON 0, _TOML 1, _YAML 2: the call's, on every return */
  uint32_t line, column;    /* from 1, column in chars; 0 when unknown; not UTF-8: its first bad byte */
  guatiao_value message;    /* a string value, freed with guatiao_value_free; ABSENT if none */
} guatiao_parse_error;

#define GUATIAO_BYTES_DATA_URI 0          /* the `how` argument's LOW BYTE */
#define GUATIAO_BYTES_BASE64   1
#define GUATIAO_BYTES_ARRAY    2
#define GUATIAO_BYTES_REFUSE   3
#define GUATIAO_READ_DATA_URIS (1 << 8)   /* and the bits above it, flags */
#define GUATIAO_PRETTY         (1 << 9)   /* JSON only; read by _json_emit */
```

- **Emitting answers a VALUE holding the text**, freed with
  `guatiao_value_free` like any other tree. No second thing to free.
- **`out` is written ABSENT on entry**, before anything can fail, as in
  `guatiao.h` and `guatiao_intake.h`: read after an error it is
  `GUATIAO_ABSENT`, never what it held. It must not hold a tree you still
  own. `out_error` of a `_parse_ex` is written empty on entry too, and is
  filled only for a document that does not parse; its `message` is the
  parser's wording and never quotes the document.
- **A format is a build-time choice, so its declarations are guarded.**
  Only `json` is on by default; compile with `-DGUATIAO_SERDE_TOML` and/or
  `-DGUATIAO_SERDE_YAML` to declare the pairs the library was built with.
- Statuses: `GUATIAO_ERR_NULL` for a null pointer the call needs,
  **`GUATIAO_ERR_ALLOC` for an allocator that is null or cannot
  allocate**, `GUATIAO_ERR_BAD_VALUE` for text that is not UTF-8 or a
  document the format refused, `GUATIAO_ERR_WRONG_KIND` for a value the
  format cannot carry, `GUATIAO_ERR_INTERNAL` if a panic was caught.

Documents as events, with no value in between (`guatiao_visitor` and
`guatiao_walker` are `guatiao.h`'s):

```c
/* a document's events into a C visitor; out_error may be NULL */
guatiao_status guatiao_json_visit      (guatiao_str text, uint32_t how, const guatiao_alloc *alloc,
                                        const guatiao_visitor *visitor, guatiao_parse_error *out_error);
/* the caller's own data, walked by a C walker, written as a document (a STRING value) */
guatiao_status guatiao_json_emit_walker(const guatiao_walker *walker, uint32_t how,
                                        const guatiao_alloc *alloc, guatiao_value *out);
/* the tape: a document as wire bytes (a BYTES value), and wire bytes as a document */
guatiao_status guatiao_json_to_wire    (guatiao_str text, uint32_t how, const guatiao_alloc *alloc,
                                        guatiao_value *out, guatiao_parse_error *out_error);
guatiao_status guatiao_json_from_wire  (guatiao_bytes bytes, uint32_t how,
                                        const guatiao_alloc *alloc, guatiao_value *out);
/* and _toml_ (GUATIAO_SERDE_TOML), _yaml_ (GUATIAO_SERDE_YAML), the same four each */
```

`_visit` stops at a callback's status and returns it; a document that
does not parse, or holds a key twice in one object, is `GUATIAO_ERR_BAD_VALUE` with where through
`out_error` (its message built in `alloc`). `_emit_walker` returns the
walker's status or the first refusal of an event (out of order or no one
complete value `GUATIAO_ERR_WRONG_KIND`; not UTF-8, not a number, a key
repeated `GUATIAO_ERR_BAD_VALUE`); TOML takes only a map, refusing
anything else with `GUATIAO_ERR_WRONG_KIND`, as `_toml_emit` does.
`_to_wire` writes the bytes `guatiao_wire_encode` writes for the value
`_parse` reads; `_from_wire` the text `_emit` writes for the value the
bytes hold; `GUATIAO_PRETTY` indents JSON. A binding decoding the tape
in its own language reads a document with one crossing and builds only
its own objects.

## A serde type as a field

`#[map(with = guatiao_serde::adapt::object)]` (an open object) or
`adapt::any` (`{}`) on a bare field, or the wrapper `Serde<T, S>`, whose
schema is `S::kind` (`Value` by default; `guatiao::Map` for an open
object; any `Schema` type of yours). A module of your own is
`pub use guatiao_serde::adapt::{from_value, to_value_in};` and a `kind`.

- **serde's data model, externally tagged**: a unit variant is its name,
  any other a map of one key; a unit or `None` is null; a newtype is its
  content; a map key that is a number or a character is its text, any
  other refused (`WrongKind`).
- **Writing** (`to_value_in`): a float keeps a fraction (`1.0` is `1.0`;
  NaN and infinity are `NotANumber`); a one-field struct under serde_json's
  number token or toml's date token is that number or that text, so a
  `serde_json::Number` under `arbitrary_precision` keeps its spelling and
  a TOML date is its text; deeper than `MAX_DEPTH` is `TooDeep`; a
  type's own `S::Error::custom` is `Unrepresentable` (no message).
- **Reading** (`from_value`): a number is visited as `i64`, `u64`, `i128`,
  `u128`, else (a fraction or exponent) the nearest finite `f64`, so
  `1.10` reads `1.1`; an integer wider than 128 bits is refused, except
  into an `f32`/`f64`. Text and bytes are borrowed; null and absent read
  as `None`. Human-readable, so a type with two forms takes its text one.
- **Errors name the key, never the value**: a struct field `a.b`, an open
  map's key `a[b]`, a position `[i]`; `missing_field` is
  `MapError::MissingKey`, everything else `BadValue` with what was
  expected (serde's quoting defaults are overridden).

## A guatiao value as a field of a serde type

`SerdeValue` is the inverse of `Serde<T, S>`: a `Value` inside a
`#[derive(Serialize, Deserialize)]` type, so a setting whose shape only a
provider knows travels through any serde format and is then read into the
provider's struct with `settings.read::<Provider>()` (a `FromValue` type;
the `MapError` names the member, `tls.verify`, `hosts[2]`). Use
`Option<SerdeValue>` for an optional one.

- **The policy is fixed**: the default `Presentation`, plus
  `reading_data_uris` when the format is human-readable. Bytes are native
  in MessagePack and CBOR, and a `data:;base64,` string in JSON, TOML and
  YAML that reads back as bytes; the price is that a text which is itself
  a data URI reads back as bytes. For another policy use `Serializable`
  and `ValueSeed`.
- **Round trip**: null, booleans, text, bytes, lists and maps (key order
  kept) are exact; an integer fitting `i64`/`u64` stays an integer, a float
  keeps its fraction (`2.0` is `2.0`); a number wider than that goes
  through an `f64`. Exact number text is `text::json`.
- **Key order does not survive every trip**: `serde_json::Value` without
  `preserve_order`, and many a page or language, sort a map's keys. `==` on
  a guatiao map counts the order; compare what came back with
  `Value::same_pairs`.
- **Absent is refused on writing** and a document nested past `MAX_DEPTH`
  is refused on reading, as everywhere else in this crate.
- **Reading uses the crate's allocator** (`Alloc::rust()`).

## Why a wrapper and a seed rather than plain impls

**Serialising carries a policy**, because JSON has no byte string and the
spelling is the document author's decision, not this crate's.

**Deserialising carries an allocator**, because every guatiao container
records the one that made it and `Deserialize::deserialize` takes no
arguments. `DeserializeSeed` is serde's own mechanism for that, and it is
what lets a host read straight into its own arena.

(The orphan rule would forbid the plain impls anyway — a consequence, not
the reason.)

## Contracts

- **A map is written in insertion order, never sorted.** A reader that
  wants them sorted can sort them; a writer that sorted them would destroy
  an order somebody chose and no reader could get it back.
- **A key repeated in one map is refused, in every format.** JSON, TOML,
  YAML and any other serde format read through `ValueSeed`, `from_str_as`,
  `from_deserializer` or `deserialize_into` refuse the document
  (`Error::Syntax`, "a key repeated in its map", with where when the
  format says; through C `GUATIAO_ERR_BAD_VALUE`). The key is never
  quoted. A nested map may repeat its parent's key, and sibling maps may
  each hold `a`.
- **A number goes out verbatim under `Numbers::RawText`, and only then.**
  `i64`/`u64` go out native whatever the policy, which is exact either
  way. Past that, `RawText` splices the number's own text in through
  serde_json's reserved token — `1.10` stays `1.10`, `1e400` and a
  200-digit integer stay numbers — and `text::json` is the one thing that
  sets it. The **default** `Presentation`, which `Serializable::from`
  carries, goes through an `f64` instead, so `1.10` goes out `1.1`: the
  token means nothing to TOML or YAML, which would write the struct out
  literally. Use `text::json`, or state the policy, when the spelling
  matters.
- **A JSON number comes back exactly only with `exact-numbers`**, which
  turns `serde_json/arbitrary_precision` on so a number arrives as its own
  text rather than as an `f64` resolved before a visitor runs. Without it,
  an integer that fits `i64`/`u64` is exact and anything else is an `f64`:
  `1.10` reads `1.1`, a 30-digit integer reads as a float, and `1e400` is
  refused by the parser. Writing is exact either way under `text::json`.
- **A parse error is its message and a position, never the document.**
  `Error::Syntax` carries the parser's own wording and where it stopped;
  the line of the document a parser's `Display` would show (TOML, YAML),
  and a key, value, tag or anchor its message would quote (YAML), are
  dropped, because a document can hold a secret. `Debug`, every field and
  the source chain are free of document text too.
- **A TOML table is read in document order**, and **a TOML date or time**
  (offset date-time, local date-time, local date, local time) **reads as
  the text it was written as** and is written back as a string.
- **A YAML `!!binary` scalar reads as its base64 text.** Reading goes
  through `deserialize_any`, which gives the seed no tag, so bytes are out
  of reach; the text is not decoded behind your back and a payload that is
  not UTF-8 is not an error.
- **A document nests at most `MAX_DEPTH` (128) containers deep**, refused
  past that. `serde_json` caps its own recursion at 128 and `toml` and
  `serde-saphyr` at less (TOML arrays about 80, YAML about 64, flow or
  block), so those refuse first; another format need not cap at all, and
  this crate reads them all.
- **What each format reads as a number.** JSON: an `i64`/`u64` is exact and
  anything else is an `f64`, unless `exact-numbers` keeps the text; `NaN`
  and infinity do not exist in JSON, and `1e400` is refused. TOML: an
  integer is exact (a 30-digit one included), a float goes through `f64`
  (`1.10` reads `1.1`), `inf` and `nan` are refused. YAML 1.2 through
  `serde-saphyr`: `1.10` reads `1.1`, `007` reads `7.0`, an integer past
  `u64` reads as a float, `0x10` and `0o17` and `1_000` read as integers
  (`16`, `15`, `1000`), `.inf`, `.nan` and `1e400` are refused, `-0` reads
  `0`. Alias expansion is bounded by the parser's budget.
- **The raw-number token is read whether or not that feature is on.**
  Any crate in a consumer's graph can enable
  `serde_json/arbitrary_precision`; a reader that did not know the token
  would then turn every number into a map, with no error to show for it.
  Note the two tokens differ: the writer splices raw JSON through
  `…::RawValue`, a number arrives under `…::Number`.
- **Bytes go native into a format that has them**, whatever `Presentation`
  says — a native byte string round-trips and a spelling cannot.
- **A `data:;base64,` string becomes bytes only with
  `reading_data_uris()`.** On, bytes survive a JSON round trip; also on, a
  string that happens to look like a data URI silently becomes bytes.
- **`GUATIAO_ABSENT` is refused, not written as null.** Absent is the
  answer to a lookup, not something a container holds; a map expresses it
  by not holding the key.
- **A map with a key that is not UTF-8 is refused**, as the value model
  refuses it; a lossy replacement would silently rename the key.
- **An unknown tag is refused**, rather than written as something a reader
  would believe — and so is a node whose tag and payload disagree, rather
  than written as a `0`, a `false` or an empty string.

## Gotchas

- `base64` is the **standard** alphabet, not URL-safe: inside a JSON
  string `+` and `/` need no escaping, so URL-safe would buy nothing and
  differ from every other producer.
- `from_base64` is strict — wrong length, a character outside the
  alphabet, or padding anywhere but the end is `None`. A lenient decoder
  turns a typo into different bytes.
- Escaping is serde's. This crate has no second answer to it.
- `Bytes::read_data_uris` is a constant `false` and ignores `self`. The
  live switch is `Presentation::reading_data_uris()`, read back with
  `reads_data_uris()`.
- **`unsafe` lives in `src/exports.rs` alone**, checked by
  `tests/unsafe_stays_in_exports.rs`; every other module carries
  `#![forbid(unsafe_code)]`.
