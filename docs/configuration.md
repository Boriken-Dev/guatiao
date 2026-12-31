# Configuration files

A program that reads its configuration with serde and describes it with
guatiao carries two sets of attributes on one type, one for each, and
the two drift: a field renamed for one is missed by the other. Read the
file **through guatiao** instead. The text becomes a value, the value
becomes the type through `FromValue`, and the schema and the form come
from the same derive: one set of attributes, nothing to keep in step,
and no serde derive on the type.

```toml
[dependencies]
guatiao = { version = "=0.0.0-alpha.1", features = ["derive"] }
guatiao-serde = { version = "=0.0.0-alpha.1", features = ["toml"] }
anycfg = { git = "https://github.com/jose-pr/anycfg-rs", rev = "840e5a16bfc15b7a9d8f0beb4865ce60cb3e77f1" }   # reads the file
guatiao-intake = { version = "=0.0.0-alpha.1", features = ["derive"] }   # for a form
```

## The type

```rust
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

use guatiao::{FromValue, Schema, ToValue};
use guatiao_intake::Form;

/// The certificate the daemon presents.
#[derive(ToValue, FromValue, Schema, Debug, PartialEq)]
#[map(untagged, rename_all = "lowercase")]
pub enum Tls {
    /// The machine's own identity.
    Identity,
    /// A certificate and its key, from files.
    Files { certificate: PathBuf, key: PathBuf },
}

#[derive(ToValue, FromValue, Schema, Form, Debug, PartialEq)]
#[form(section(id = "net", label = "Network"))]
pub struct Daemon {
    /// Where to listen.
    #[schema(section = "net")]
    #[form(placeholder = "0.0.0.0:7000")]
    pub listen: SocketAddr,
    /// The address to advertise, when it is not the one listened on.
    #[schema(section = "net")]
    pub advertise: Option<IpAddr>,
    pub tls: Tls,
    /// Where state is kept.
    #[map(default = PathBuf::from("/var/lib/daemon"))]
    pub state: PathBuf,
    /// Each plugin's own settings, which the plugin describes.
    #[map(default, with = guatiao_serde::adapt::object)]
    pub plugins: BTreeMap<String, toml::Table>,
}
```

Every other field type is one guatiao already reads and describes: an
address is its text with a `pattern`, a path its text, an `Option` may
be left out. `Tls` is written either as the word `identity` or as a table with
two keys; an enum whose variants differ in **kind** needs no tag, and
reads the same way in every language
([Encodings](encodings.md#variants-told-apart-by-kind)).

## Reading the file

```rust
use anycfg::{Formats, Options};
use guatiao::schema::SchemaRef;
use guatiao::schema::validate::validate_map;
use guatiao::{Alloc, FromValue, Schema, Value};
use guatiao_serde::Presentation;

// guatiao-serde's `anycfg` feature registers the formats the build has, TOML,
// JSON and YAML, as codecs over a value. The rules are the caller's: here a
// `.cfg` file names its format on its first line, and is TOML without one.
let mut formats = Formats::<Value>::new();
guatiao_serde::anycfg::register(&mut formats, Presentation::new())?;
formats.register_auto(["cfg"], "toml")?;
let value = formats.from_str(&text, Options::new().name("daemon.toml"))?;

// The schema refuses what the type does not declare, a misspelled key
// included, naming the key; reading alone would skip it.
let schema = Daemon::schema()?;
validate_map(SchemaRef::new(&schema).ok_or("not a schema")?, &value)?;

let daemon = Daemon::from_value(&value)?;
```

[anycfg](https://github.com/jose-pr/anycfg-rs) names no format, and guatiao
names no rule. guatiao-serde's `anycfg` feature registers each format its build
has into a `Formats<Value>` you own: `toml` (`.toml`), `json` (`.json`) and
`yaml` (`.yaml`, `.yml`), each a reader and a writer, with a refusal that
carries the parser's line and column and never an excerpt of the file. Every
rule is set on your `Formats`: more extensions, `register_auto` so a `.cfg`
file names its format on its first line (`#!json`, `#!yaml`, `#!toml`),
`register_marker` for a `%YAML` document, the default format and the size
limits (`Options::max_bytes`). guatiao's own libraries are described by
`<name>.guatiao` files read this way, with the rule that the file's name never
chooses and a first line does, else TOML.

A refusal names where it happened, `tls`, `listen` or `peers[0]`, and
never quotes the value: a configuration can hold a secret. A TOML date
or time reads as the text it was written as.

## Describing it

```rust
use guatiao_intake::{FormRef, Screen, check};
use guatiao_serde::text::json;

let schema = Daemon::schema()?;
let form = Daemon::form(Alloc::rust())?;
check(
    SchemaRef::new(&schema).ok_or("not a schema")?,
    FormRef::new(&form).ok_or("not a form")?,
)?;

// The schema is a JSON Schema: an editor that reads one completes and
// checks the file as it is written.
let document = json::to_string_pretty(&schema, Presentation::new())?;
```

## A form over a stored secret

A form shows a stored configuration through `redact` and puts back, with
`unredact`, each secret the person left alone. Mark what decides where a
secret is sent, or a changed host takes the stored password with it:
`#[schema(destination)]` on a host, a port or a certificate authority,
`#[schema(destination = "origin", format = "uri")]` on a URL whose path may
change, `#[schema(identity)]` on the field that names a list's element, and
`#[schema(secret_name)]` on the name of a secret kept in a store.
[Encodings](encodings.md#a-stored-secret-does-not-follow-a-changed-destination)
has the rule, and what it leaves to the program.

## From serde's attributes

| serde | guatiao |
| --- | --- |
| `#[serde(rename = "..")]`, `rename_all` | `#[map(rename = "..")]`, `#[map(rename_all = "..")]` |
| `#[serde(default)]`, `default = ".."` | `#[map(default)]`, `#[map(default = <expr>)]`; on a struct, `#[map(default)]` takes each field's default from the struct's `Default` |
| `#[serde(skip)]`, `skip_serializing_if` | `#[map(skip)]`, `#[map(skip_serializing_if = path)]` |
| `#[serde(flatten)]`, `transparent`, `deny_unknown_fields` | the same names under `#[map(..)]` |
| `#[serde(tag = "..")]` | `#[map(tag = "..")]` |
| `#[serde(untagged)]` | `#[map(untagged)]`, when no two variants are of one kind |
| `serde_with::DisplayFromStr` | `#[map(as_text)]`: `Display` out, `FromStr` in, a string in the schema |
| `#[serde(with = "..")]` | `#[map(with = path)]`, below |

`#[map(as_text)]` suits a type with a text form and no value traits of
its own; `#[schema(format = "..")]` or `#[schema(pattern = "..")]` beside
it say what the text holds.

## A shape of your own: `with`

`with` names a module that writes, reads and describes the field, for a
shape nothing above gives: here a timeout written as whole milliseconds.
Its `kind` is the field's schema, so a field described by hand needs
nothing more.

```rust
mod millis {
    use std::time::Duration;

    use guatiao::schema::KindBuilder;
    use guatiao::{Alloc, FromValue, MapError, Schema, ToValue, Value, ValueError};

    pub fn to_value_in(timeout: &Duration, alloc: Alloc) -> Result<Value, ValueError> {
        let ms = u64::try_from(timeout.as_millis()).map_err(|_| ValueError::OutOfRange)?;
        ms.to_value_in(alloc)
    }

    pub fn from_value(value: &Value) -> Result<Duration, MapError> {
        u64::from_value(value).map(Duration::from_millis)
    }

    pub fn kind(alloc: Alloc) -> KindBuilder {
        u64::kind(alloc).description("milliseconds")
    }
}

#[derive(ToValue, FromValue, Schema)]
struct Retry {
    #[map(with = millis)]
    timeout: std::time::Duration,
}
```

## A type from serde

`plugins` above holds `toml::Table`s, a type guatiao has no impls for.
Any type serde reads and writes can be a field: `guatiao-serde`
converts it through serde.

- **A bare field** names a module: `#[map(with =
  guatiao_serde::adapt::object)]` describes it as an open object,
  `adapt::any` as any value. A `BTreeMap` of tables is one field, as
  `plugins` is.
- **A wrapper**, `guatiao_serde::Serde<T>`, describes it as any value;
  `Serde<T, guatiao::Map>` as an open object, and `Serde<T, S>` as any
  type `S` of yours that implements `Schema`. The value is `.0`.

```rust
use guatiao::{FromValue, Map, Schema, ToValue};
use guatiao_serde::Serde;

#[derive(ToValue, FromValue, Schema)]
pub struct Plugin {
    #[map(with = guatiao_serde::adapt::any)]
    pub extra: toml::Value,
    pub settings: Serde<toml::Table, Map>,
}
```

A value crosses in serde's data model, a variant externally tagged, and
a TOML date or time is the text it was written as. Writing keeps a
number's spelling when serde hands over its text (`serde_json` with its
`arbitrary_precision`, which `guatiao-serde`'s `exact-numbers` turns
on). Reading hands serde an integer of up to 128 bits or the nearest
`f64`, so `1.10` reads as `1.1`, and a wider integer is refused. A
module of your own reuses the two conversions and gives its own schema:

```rust
mod plugin_settings {
    pub use guatiao_serde::adapt::{from_value, to_value_in};

    pub fn kind(alloc: guatiao::Alloc) -> guatiao::schema::KindBuilder {
        guatiao::schema::KindBuilder::any_in(alloc).description("read by the plugin")
    }
}
```

## A type described by coqui-builder

A struct built field by field can derive coqui-builder's `Describe` instead, and
`guatiao-builder` makes everything guatiao does with a type from that description: the
schema (`schema`, which `form_for` and `for_schema` then show), the value (`to_value`), and
the type back from a value (`from_value`, `from_value_over` to lay a value over a base). A
duration is a number of seconds or its text, and the value of an untagged enum's text side
is a string; both are stated in the encodings page. `Described<T>` holds such a type as a
guatiao value, a schema and a field, and `with_module!` writes the `with` module for a
field of one inside a struct guatiao derives.

```rust
use coqui_builder::Describe;
use guatiao::schema::SchemaRef;
use guatiao::{Alloc, Map, Value};
use guatiao_builder::{from_value_over, schema};

#[derive(Describe, Debug, PartialEq)]
struct Listener {
    host: String,
    #[map(default = 8080)]
    port: u16,
}

let document = schema(&Listener::description())?;
let form = guatiao_intake::for_schema(
    SchemaRef::new(&document).ok_or("not a schema")?,
    Alloc::rust(),
)?;

let mut value = Map::new();
value.set("port", 9000u16);
let listener = from_value_over(
    Listener {
        host: "h".into(),
        port: 1,
    },
    &Value::from(value),
)?;
```

## Keys nobody declared: `rest`

A table with some keys of its own and any number of others, plugin
settings beside a name, is one field of `#[map(rest)]`: it takes exactly
the keys no other field declares, each read as the map's value type, and
writes its own after the declared ones. The schema allows other keys of that
value's kind, and the rest field is not a property. A `guatiao::Map` keeps
them in the document's order and takes any value; a `BTreeMap<String, T>`
sorts them and reads each as a `T`.

```rust
use guatiao::{FromValue, Map, Schema, ToValue, Value};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
struct Plugin {
    name: String,
    #[map(rest)]
    settings: BTreeMap<String, u32>,
}

let mut table = Map::new();
table.set("name", "gzip");
table.set("level", 6u32);
let plugin = Plugin::from_value(&Value::from(table))?;
```

An error inside one of those keys names the key itself (`level`, not
`settings.level`). `rest` differs from `#[map(flatten)]` on a map: a flattened
map reads the whole table, declared keys included, where `rest` reads only
what the others left. It stands alone on its field, once per struct, on a
struct with named fields; it is refused beside `deny_unknown_fields`, on an
`Option` and on an enum's variant. A `#[map(flatten)]` member beside it needs
a `Schema` of its own, which says the keys it takes.

## The options of a connection string

[guamo](https://github.com/Boriken-Dev/guamo) reads an address such as
`vnc://host?quality=3&view-only` into its parts, by the rules a dialect states, and
`guatiao-guamo` gives those options a schema. `SchemaDialect` is a dialect whose options
the schema declares: one marked sensitive is hidden wherever the string is shown or saved.
`read` gives the options as a value, each typed by its field and within its limits, and
refuses one the schema does not declare, naming the ones it does. A nested field is
written by its path (`tls.ca=…`) and a list by repeating its option. A field left out is
left out of the value, so the caller puts in the rest and judges the whole with
`schema::validate`.

The crate's
[README](https://github.com/Boriken-Dev/guatiao/blob/main/crates/guatiao-guamo/README.md)
has a worked example, and its `AGENTS.md` beside it states every rule.

## Renaming a setting

A field has one name, the one its schema shows, so there is no `alias`. A
program that still reads files with the old name moves the value to the new
key after reading the text and before checking it:

```rust
use guatiao::{FromValue, Map, Schema, ToValue, Value};

#[derive(Debug, PartialEq, ToValue, FromValue, Schema)]
struct Limits {
    max_peers: u32,
}

// A file written while the field was called `peers`.
let mut table = Map::new();
table.set("peers", 8u32);

// Before the check: the old key's value under the new one, unless the
// file has both.
if !table.contains_key("max_peers")
    && let Some(peers) = table.remove("peers")
{
    table.set("max_peers", peers);
}
let limits = Limits::from_value(&Value::from(table))?;
```

A file with both keys keeps its old one, and the check refuses it by name.
