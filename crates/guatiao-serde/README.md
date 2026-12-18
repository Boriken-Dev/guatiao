# guatiao-serde

[![Crate](https://img.shields.io/crates/v/guatiao-serde.svg)](https://crates.io/crates/guatiao-serde)
[![docs.rs](https://img.shields.io/docsrs/guatiao-serde)](https://docs.rs/guatiao-serde)
[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](https://github.com/Boriken-Dev/guatiao/blob/main/LICENSE)
[![CI](https://img.shields.io/github/actions/workflow/status/Boriken-Dev/guatiao/test.yaml)](https://github.com/Boriken-Dev/guatiao/actions/workflows/test.yaml)

serde for [guatiao](https://crates.io/crates/guatiao) values: **one pair of
impls, every serde format**. JSON, MessagePack, CBOR, TOML, YAML, RON — and
a format this crate has never heard of works too, because it speaks serde
rather than any one format.

> **Status: alpha.** Released in lockstep with `guatiao`.

## Features

- **Serialising carries a policy.** JSON has no byte string, so something
  has to decide how one is spelled. `Presentation` is that decision, and it
  belongs to whoever writes the document: a `data:;base64,` URI by default,
  or bare base64, or an array of numbers, or a refusal. A format that *has*
  a byte string gets one natively whatever the policy says.
- **Deserialising carries an allocator.** Every guatiao container records
  the allocator that made it, and `Deserialize::deserialize` takes no
  arguments to name one with. `ValueSeed` is serde's own answer —
  `DeserializeSeed` exists to carry state into a deserialisation — and it is
  what lets a host read a document straight into its own arena.
- **Numbers are written exactly through `text::json`**, spelling included —
  `1.10`, `1e400`, a 200-digit integer — and read exactly with the
  `exact-numbers` feature, which has a cost in the rest of your build (see
  below).
- **Any serde type as a field of a derived type**, with no impls of
  guatiao's traits: `#[map(with = guatiao_serde::adapt::object)]` or
  `adapt::any` on a bare field, or the wrapper `Serde<T, S>`.
- **A C surface** with its own `include/guatiao_serde.h`.

## Installation

```toml
[dependencies]
guatiao-serde = { version = "=0.0.0-alpha.1", features = ["toml", "yaml"] }
```

| Flag | Adds | Needed for |
| --- | --- | --- |
| `json` (default) | `serde_json`, with `raw_value` | `text::json` |
| `exact-numbers` | `json`, and `serde_json/arbitrary_precision` | reading a JSON number as its own text; **read the cost below** |
| `toml` | `toml`, with `preserve_order` | `text::toml`; **read the note below** |
| `yaml` | `serde-saphyr` | `text::yaml` |
| `anycfg` | `anycfg` (a git dependency until it is published) | `anycfg::register`, below |
| `c-header` | `cbindgen` | regenerating the committed C header |

**`anycfg`** registers the formats the build has into an
[anycfg](https://github.com/jose-pr/anycfg-rs) `Formats<Value>` you own:
`guatiao_serde::anycfg::register(&mut formats, Presentation::new())?` adds
`toml`, `json`, and `yaml` (also `yml`) as readers and writers. Everything
that is a rule stays yours: other extensions, a `.cfg` file naming its format
on a `#!` line (`register_auto`), a marker, the default format and the size
limits. A refusal carries the parser's line and column and its words, never
an excerpt of the document, and a repeated key is `duplicate key` in every
format.

**`exact-numbers` reaches the rest of your build.** Cargo unifies features,
so with it on, `serde_json/arbitrary_precision` is on for every crate that
uses `serde_json`: `#[serde(untagged)]` and `#[serde(flatten)]` numbers in
unrelated crates stop deserialising (`data did not match any variant`,
`invalid type: map, expected f64`). That is why it is not part of `json`.
A binary that is the only thing in its build, or a C library built from
this crate with `--all-features`, can turn it on; a library crate should
not.

**`toml` turns on `toml/preserve_order` for the whole build**, so a table
is read in the order the document wrote it, as JSON and YAML are, instead
of sorted. Cargo unifies that feature too: every other crate in the build
using `toml` gets a `toml::Table` that keeps its keys in insertion order
rather than sorting them, so iterating one, or the text `toml` writes from
one, comes out in that order, and `indexmap` joins the build. Reading a
table by key is unaffected.

## Quick start

```rust
use guatiao::value::alloc::Alloc;
use guatiao::{Map, Value};
use guatiao_serde::{Serializable, ValueSeed, text::json};
use serde::de::DeserializeSeed;
# fn main() -> Result<(), Box<dyn core::error::Error>> {
# use guatiao_serde::Presentation;

let mut map = Map::new();
map.set("port", 5900);
let map = Value::from(map);

let text = json::to_string(&map, Presentation::new())?;        // {"port":5900}
let packed = rmp_serde::to_vec(&Serializable::from(&map))?;    // MessagePack

let mut de = serde_json::Deserializer::from_str(&text);
let back = ValueSeed::new(Alloc::rust()).deserialize(&mut de)?;
# assert_eq!(text, r#"{"port":5900}"#);
# assert!(!packed.is_empty());
# let back: &Map = (&back).try_into()?;
# let port: u32 = back.required("port")?.try_into()?;
# assert_eq!(port, 5900);
# Ok(())
# }
```

## What survives, and what does not

| | out | in |
|---|---|---|
| numbers within `i64`/`u64` | exact | exact |
| numbers past that, via `text::json` | **exact** (`1.10`, `1e400`, 200 digits) | read through an `f64`: `1.10` is `1.1`; `1e400` is refused |
| ... and with `exact-numbers` | exact | **exact**, spelling included |
| numbers past that, default `Presentation` | rounded through `f64` | — |
| numbers in TOML | integers and floats as the format has them | an integer exact, even 30 digits; a float through `f64` (`1.10` is `1.1`) |
| numbers in YAML | the same | through `f64`: `1.10` is `1.1`, `007` is `7.0`, an integer past `u64` is a float |
| a TOML date or time | its text, as a string | the text it was written as |
| bytes, binary format | native | native |
| bytes, JSON | per `Presentation` | string, unless asked |
| bytes, YAML `!!binary` | per `Presentation` | its base64 text |
| absent | refused | n/a |

Two asymmetries are worth knowing before you rely on them.

**Verbatim is a policy, not the default.** `Numbers::RawText` splices a
number's own text into the document through serde_json's reserved token,
and `text::json` sets it. The default `Presentation` — what
`Serializable::from(&value)` carries — does not, because the token means
nothing to TOML or YAML, which would write it out literally. Under the
default, anything past `i64`/`u64` goes out through an `f64`, so `1.10`
becomes `1.1`.

**Reading is exact only with `exact-numbers`.** It turns
`serde_json/arbitrary_precision` on, so a number arrives as its own text
rather than as an `f64` resolved before a visitor ever runs. Without it
the number is whatever serde_json hands the visitor: an integer that fits
`i64`/`u64` exact, anything else an `f64`.

A repeated key in one map refuses the document in every format, JSON
included (`a key repeated in its map`, with a position and without the key;
TOML's and YAML's parsers say duplicate), whichever reader is used. A document that does not parse is `Error::Syntax`: the parser's
message and a `Position`, never a line of the document, which may hold a
secret. TOML tables are read in document order.

## API overview

| Item | Purpose |
| --- | --- |
| `Serializable` | a value as a `serde::Serialize`, with its `Presentation` |
| `ValueSeed` | a `DeserializeSeed` that builds a value through a named allocator |
| `Presentation`, `Bytes`, `Numbers` | how bytes and out-of-range numbers are written |
| `text::{json, toml, yaml}` | `to_string` / `from_str` for each, behind its feature |
| `adapt::{any, object}`, `Serde<T, S>` | any serde type as a field of a derived type: a `with` module, or a wrapper whose schema is `S`'s |

## Development

Part of the [guatiao](https://github.com/Boriken-Dev/guatiao) workspace;
its README has the commands.

## License

**Mozilla Public License 2.0**, like the rest of the workspace — see
[LICENSE](https://github.com/Boriken-Dev/guatiao/blob/main/LICENSE).
