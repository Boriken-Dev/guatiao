# Encodings

A value crosses between languages as one of eight kinds: null, boolean,
number, string, bytes, list, map, and the absent marker. Everything else
a program holds, a duration, a timestamp, an address, a set, is written
as one of those kinds in a form fixed here. **The form is the contract**:
any language that reads and writes these forms interoperates, and a
library type in one language is only one implementation of a form.

Each entry gives the value form, a JSON-shaped example, what a reader
accepts, and the [JSON Schema](https://json-schema.org/draft/2020-12)
(2020-12) that describes the form. The examples are JSON because JSON's
shapes are the value kinds; a number is kept as the exact text that
wrote it, so `18446744073709551615` and `0.1` cross unrounded.

A **schema describes what is written.** Where a reader also accepts
another spelling (a duration as a number of seconds), the schema does not
declare it, and a validator holding the schema refuses it.

`format` is an annotation: it names what the text holds and no
validator in this project refuses a value for failing it. `pattern`,
lengths, bounds, `uniqueItems`, `prefixItems`, `propertyNames` and `not`
are enforced (`pattern` only where the build carries a regular
expression engine).

## Containers and any value

| form | example | schema |
| --- | --- | --- |
| any value | `{"a": [1, null]}` | `{}` |
| a map of any keys and values | `{"host": "a", "n": 1}` | `{"type": "object", "additionalProperties": {}}` |
| a list of anything | `[1, "a", null]` | `{"type": "array", "items": {}}` |
| text | `"héllo"` | `{"type": "string"}` |
| a number, its text kept | `123456789012345678901234567890.5` | `{"type": "number"}` |
| bytes | (no JSON spelling) | `{"type": "bytes"}`, this project's own type |

## A character

Text of exactly one Unicode code point.

```json
"é"
```

Schema: `{"type": "string", "minLength": 1, "maxLength": 1}`.
Lengths count code points, as JSON Schema does: `"🦀"` is one.

## Sequences, sets, fixed arrays, tuples, nothing

| form | example | schema |
| --- | --- | --- |
| a sequence | `[3, 1, 2]` | `{"type": "array", "items": T}` |
| a set: no element repeated | `["a", "b"]` | `{"type": "array", "items": T, "uniqueItems": true}` |
| an array of exactly N | `[10, 0, 0, 1]` | `{"type": "array", "items": T, "minItems": N, "maxItems": N}` |
| a tuple: a kind per position | `[7, "x"]` | see below |
| nothing (a unit) | `null` | `{"type": "null"}` |

A set is written in the order its implementation iterates: a sorted set
sorted, a hash set in no reproducible order. A reader **refuses** a set
with an element equal to an earlier one rather than dropping it. Numbers
are equal by what they denote (`1` and `1.0`), everything else
structurally.

A tuple of N positions:

```json
{
  "type": "array",
  "prefixItems": [{"type": "integer"}, {"type": "string"}],
  "items": false,
  "minItems": 2,
  "maxItems": 2
}
```

A reader refuses a list of any other length, and reports an element of
the wrong kind by its position (`[1]`). A record whose fields are
positions (a tuple struct) is written the same way.

## Maps keyed by something other than text

An object whose keys are each key's text. The schema states the key's
shape in `propertyNames`, applied to the key as text:

```json
{"2": "two", "10": "ten"}
```

| key | text | `propertyNames` |
| --- | --- | --- |
| text | itself | none |
| unsigned integer | decimal digits, no sign, no leading zero (`0`, `10`) | a `pattern`, below |
| signed integer | the same with an optional `-` | a `pattern`, below |
| character | the character | `{"type": "string", "minLength": 1, "maxLength": 1}` |
| boolean | `true` or `false` | `{"type": "string", "enum": ["false", "true"]}` |
| an address | as below | that address's schema |
| a path | as below | none |

The integer keys' `propertyNames`, unsigned then signed:

```json
{"type": "string", "pattern": "^(0|[1-9][0-9]*)$"}
{"type": "string", "pattern": "^-?(0|[1-9][0-9]*)$"}
```

The value schema is `additionalProperties`. A reader refuses a key that
does not read back (`01`, `x` for an integer), and two keys that read as
one key (`::1` and `0:0::1`).

## Paths

The path's text, `"/etc/ssl/ca.pem"`, schema `{"type": "string"}`. A
path that is not valid Unicode has no text and is refused when written,
never written with replacement characters, which would name another
path.

A field that says more than its type does so with [`format`](#how-a-text-is-asked-for).

## How a text is asked for

Four names of `format` say how a person is asked for a text. They say
nothing of the value, and no reader refuses one for them.

| `format` | the text is | a form made from the schema draws |
| --- | --- | --- |
| `"new-password"` | a password that is being made | `new_password`: masked, and typed twice |
| `"file-path"` | the path of a file that is there | `file`: a text box with a button to choose one |
| `"new-file-path"` | the path of a file to be made | `new_file`: the same, chosen as one is saved |
| `"folder-path"` | the path of a folder | `folder` |

- Mark a new password `x-sensitive` too: the format masks the box in a
  form, and only the mark keeps the value out of a log or a report.
- A path that is a secret is drawn as one, with no button.
- They are read where the form is made from the schema, and a form that
  is written is [laid over](#a-written-form) that one: it names a widget
  only to draw another.
- A path belongs to the computer the program runs on, which need not be
  the one the form is on: the button is there only where the application
  gives a chooser.
- A list's elements are typed as before, whatever their format.

## A written form

A form (guatiao-intake's `sections` and `fields`, as a value) that is
written, by a provider or by a host, is shown laid over the one the schema
implies, so it says only what it adds or changes:

- a field's hints are the implied ones, with each hint the written form
  gives in its place, hint by hint;
- a field's sub-form (`form`) is laid over the implied sub-form by this
  same rule;
- the sections are the written ones, or the implied ones where the written
  form has no `sections`;
- what is written is kept as written, a hint or a member of the form this
  vocabulary does not know included.

`guatiao_intake_provider_form` and `guatiao_intake_form_for` answer it.
Nothing written is dropped or refused: `guatiao_intake_check` says what
is wrong. With no schema the written form is answered alone.

## Network addresses

The address's usual text form.

| address | example | schema |
| --- | --- | --- |
| IPv4 | `"10.0.0.1"` | `{"type": "string", "format": "ipv4"}` |
| IPv6 | `"::1"` | `{"type": "string", "format": "ipv6"}` |
| either | `"10.0.0.1"`, `"::1"` | `{"type": "string", "anyOf": [{"format": "ipv4"}, {"format": "ipv6"}]}` |
| IPv4 socket | `"10.0.0.1:5900"` | `{"type": "string", "pattern": "^([0-9]{1,3}\\.){3}[0-9]{1,3}:[0-9]{1,5}$"}` |
| IPv6 socket | `"[fe80::1%2]:443"` | `{"type": "string", "pattern": "^\\[[0-9A-Fa-f:.]+(%[0-9]+)?\\]:[0-9]{1,5}$"}` |
| either socket | both of the above | the two joined, below |

Either socket address:

```json
{"type": "string",
 "pattern": "^(([0-9]{1,3}\\.){3}[0-9]{1,3}|\\[[0-9A-Fa-f:.]+(%[0-9]+)?\\]):[0-9]{1,5}$"}
```

An IPv6 socket address is the address in brackets, an optional numeric
zone after `%`, a colon and the port.

## Non-zero integers

An integer, never zero.

```json
{"type": "integer", "minimum": 1, "maximum": 4294967295}
```

for an unsigned width, and for a signed one the width's bounds and
`"not": {"const": 0}`:

```json
{"type": "integer", "minimum": -9223372036854775808,
 "maximum": 9223372036854775807, "not": {"const": 0}}
```

## Dates and times

Four forms, each a string and none of them with a time zone: a calendar
date, a time of day, the two together (a **civil** date and time, what a
wall clock shows), and an **instant**. The calendar is the proleptic
Gregorian one with no leap seconds, and every form covers the years 0000
to 9999, which is what four digits write; a value outside them is
refused, written or read.

| form | example | schema |
| --- | --- | --- |
| a date | `"2026-10-21"` | `{"type": "string", "format": "date"}` |
| a time of day | `"13:45:00.5"` | a `pattern`, below |
| a civil date and time | `"2026-10-21T13:45:00.5"` | a `pattern`, below |
| an instant | `"2026-10-21T13:45:00.5Z"` | `{"type": "string", "format": "date-time"}` |

The time of day and the civil date and time state a `pattern` rather
than a `format`, because JSON Schema's `time` and `date-time` formats
require an offset and these forms have none. The time of day, then the
civil date and time:

```json
{"type": "string", "pattern": "^([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9](\\.[0-9]{1,9})?$"}
{"type": "string",
 "pattern": "^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])[Tt]([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9](\\.[0-9]{1,9})?$"}
```

A pattern cannot know how long a month is; the reader refuses
`2026-02-30` as well.

**Written**: a date as `YYYY-MM-DD`; a time as `HH:MM:SS`, then `.` and
the fraction of a second with trailing zeros removed, none when it is
zero; a civil date and time as the date, `T` and the time; an instant as
its UTC date and time followed by `Z`.

**Read** with this grammar, RFC 3339's (section 5.6) with the offset
left out of the forms that have none:

```text
date       = year "-" month "-" day
time       = hour ":" minute ":" second [ "." 1*9DIGIT ]
date-time  = date ("T" / "t") time                    ; a civil date and time
instant    = date-time ( "Z" / "z" / offset )
offset     = ("+" / "-") hh ":" mm                    ; hh 00-23, mm 00-59
year       = 4DIGIT                                   ; 0000-9999
month      = 2DIGIT                                   ; 01-12
day        = 2DIGIT                                   ; 01 to the month's last day
hour       = 2DIGIT                                   ; 00-23
minute     = 2DIGIT                                   ; 00-59
second     = 2DIGIT                                   ; 00-59: a leap second is refused
```

An instant is read with any offset and converted to the instant it
names: `2026-10-21T19:15:00.5+05:30` is `2026-10-21T13:45:00.5Z`, and
`-00:00` (RFC 3339's "offset unknown") reads as UTC. An offset that moves
the instant outside the years 0000 to 9999
(`0000-01-01T00:30:00+01:00`) is refused at the offset. A date, a time of
day and a civil date and time take no offset: a `Z` or a `+05:30` after
one is refused. A space in place of the `T`, more than nine fractional
digits and anything after the form are refused too, each naming the byte
offset it stopped at, and no refusal quotes the text.

## An exact length of time

A list of two integers, `[seconds, nanoseconds]`, the order of C's
`struct timespec`: whole seconds (0 to 18446744073709551615), then the
nanoseconds below a second (0 to 999999999).

```json
[90, 500000000]
```

```json
{
  "type": "array",
  "prefixItems": [
    {"type": "integer", "minimum": 0, "maximum": 18446744073709551615},
    {"type": "integer", "minimum": 0, "maximum": 999999999}
  ],
  "items": false,
  "minItems": 2,
  "maxItems": 2
}
```

A reader **also accepts**, and the schema does not declare:

- a **number of seconds**, read exactly from its text in the JSON number
  grammar: `1.5`, `2e-3`, `90`. Refused when negative (zero excepted),
  finer than a nanosecond (`0.0000000001`), or past the largest number of
  seconds above.
- the **map** `{"secs": 90, "nanos": 500000000}`, both keys present, as
  Rust's serde writes a duration.

Anything else is refused.

## A setting as text

A type described by coqui-builder holds each setting as one text, read by the setting's own
parser, and `guatiao-builder` moves between that text and a value by these rules, so a reader in
any language can do the same. A value's own display text is never used.

| a value | its text |
| --- | --- |
| a string | as it is |
| a boolean | `true` or `false` |
| a number, for an integer type or a duration | its plain decimal expansion, exactly: `1e3` is `1000`, `2.0` is `2`, `-0` is `0` |
| a number, for any other type | as written (`1.10` stays `1.10`) |
| null | no text: the key is not given |
| a list or a map | refused, where one text is expected |

A text becomes a value by the setting's type: a boolean when the type is `bool` and the text
`true` or `false`, a number when the type is an integer or a float and the text is a number, and
otherwise a string as written. The text that writes a `None` (see "An optional with a written
`None`") is a string whatever the type.

## A value as text

A store of text (guatiao-intake's flat store, a query string, a command line) holds a field's
value as one text, and the **field's kind** says how that text reads: the text names no type of
its own. `validate_text` checks a text against a field, `read_text` reads it as the value, and
`text_for` writes a value as its text; the three agree on every spelling below. A reader in any
language follows this table.

| the field's kind | its text | reads as |
| --- | --- | --- |
| a string | as it is | the string |
| a boolean | `true` or `false` (read: `1 0 true false yes no`, and the empty text, a flag written bare, is true) | a boolean |
| an integer | JSON's integer grammar: `-12`, never `+1`, `1.0` or `012` | a number keeping that text |
| a real number | JSON's number grammar, finite: `1.10` stays `1.10`; never `inf`, `NaN` or `1e999` | a number keeping that text |
| a choice (`enum`, `const`) | the member's text: a string as it is, a number as written | the first member, in declared order, whose text it is: `1` in `[1, "a"]` is the number |
| bytes | standard base64 (RFC 4648 section 4: `A-Za-z0-9+/`), padded with `=`, no prefix, no line breaks; no bytes is the empty text | the bytes |
| an open value (a kind no schema describes: `{}`, `true`) | compact JSON (RFC 8259), a string quoted | see below |
| a union | the text of its scalar alternative | its scalar alternatives in declared order, the first that reads it |
| null | no text: an optional is a key that is not there | refused |
| a list, a tuple, an object, a variant | no one text: a store spells these by their members | refused |

Bytes are read strictly: a length that is not a multiple of four, a character outside the alphabet
and `=` anywhere but the end are refused, so a typo is an error and never other bytes.

**An open value.** It is written as compact JSON: no whitespace, an object's keys in the value's
order, `"` `\` `\b` `\f` `\n` `\r` `\t` and every other control character below U+0020 escaped
(`\u00xx`, lowercase), `/` and everything outside ASCII as it is. A value holding bytes, an absent
marker, text or a key that is not UTF-8 or a number outside JSON's grammar has no text. It is read
as JSON when the whole text is one JSON document (`12` is a number, `true` a boolean, `"on"` the
string `on`, `{"a":1}` an object), and otherwise as the string written (`on` is `on`). A text whose
first non-blank character is `{`, `[` or `"` must be one JSON document with no key repeated in an
object, or it is refused; it is a mistake to name, never a string to keep.

A refusal names the field and what it wanted, and never quotes the text, which may be a secret.
What the kind reads is not what its bounds allow: `70000` for a port bounded at 65535 reads as the
number, and the check refuses it.

## A length of time as text

A type described by coqui-builder holds a duration as one text, which its own
parser reads, and `guatiao-builder` carries it as a string beside the number of
seconds above. The text is a decimal number and an optional unit, one of `ns`,
`us`, `ms`, `s`, `m` or `h`; with no unit it is seconds. There is no sign, no
space and no compound form (`1m30s`):

```json
"30s"
"250ms"
"1.5h"
"0.25"
```

The number is read exactly from its decimal text. A negative number, a fraction
finer than a nanosecond, an overflow, an empty number and an unknown unit are
refused. It is written in one form: whole seconds as `30s`, else whole
milliseconds as `250ms`, else microseconds, else nanoseconds. The schema of a
field of that type admits either spelling:

```json
{
  "anyOf": [
    {"type": "number", "minimum": 0},
    {"type": "string", "pattern": "^[0-9]+(\\.[0-9]+)?(ns|us|ms|s|m|h)?$"}
  ]
}
```

A `[seconds, nanoseconds]` pair is not read there: it is guatiao's own
encoding of a `Duration`, above, and is refused. guatiao never interprets the text:
a reader in another language passes the string through to the described type's parser, and
only the schema's pattern checks its spelling.

## An enum of texts and one table, as text

A type described by coqui-builder can be an untagged enum whose arms are names or
single values (`true`, `"auto"`, `30`) and at most one table. The names and single
values are one **string**, whose meaning the type's parser decides, and the table is
the structured arm; a reader tells them apart by the kind of the value, as in
"Variants told apart by kind" above. A boolean or a number written there is read as its
text (`true`, `30`), so the schema does not map a boolean to a boolean arm:

```json
{"anyOf": [
  {"type": "string"},
  {"type": "object", "properties": {"size": {"type": "integer"}}, "additionalProperties": false}
]}
```

A text-side value is the text its arm writes (`"false"`); an empty table still chooses the
structured arm, with its defaults.

## A calendar length: span

A length in **calendar units**: years, months, weeks, days, hours,
minutes, seconds and nanoseconds, each counted on its own, with one sign
for the whole span. Two spans are equal unit by unit: `P1D` is not
`PT24H`, because where a calendar applies a span a day is not always 24
hours. The text is an ISO 8601 duration, schema
`{"type": "string", "format": "duration"}`.

```json
"P1Y2M3W4DT5H6M7.5S"
```

**Written** (canonical): `-` for a negative span, `P`, then each non-zero
unit in this order with its designator: years `Y`, months `M`, weeks
`W`, days `D`; then, if any of hours, minutes, seconds or nanoseconds is
non-zero, `T` and hours `H`, minutes `M`, seconds `S`. The seconds carry
the nanoseconds as a fraction with trailing zeros removed (`7.5S`,
`0.000000001S`). The zero span is `PT0S`. Each number is decimal digits
with no leading zero, at most 9223372036854775807.

**Read**, either of two forms.

ISO 8601:

```text
span       = [ "+" / "-" ] ("P" / "p") date-part [ time-part ]    ; at least one unit
date-part  = [ n "Y" ] [ n "M" ] [ n "W" ] [ n "D" ]              ; in this order
time-part  = ("T" / "t") [ n "H" ] [ n "M" ] [ n [ "." 1*9DIGIT ] "S" ]   ; at least one unit
n          = 1*DIGIT                                              ; at most 9223372036854775807
```

Designators are read in either case. Only the seconds take a fraction.
`-PT0S` is the zero span, which has no sign.

Friendly:

```text
span       = [ "-" ] *SP item *( *SP item ) *SP
item       = n unit / n "." 1*9DIGIT "s"
unit       = "y" / "mo" / "w" / "d" / "h" / "m" / "min" / "s"
           / "ms" / "us" / "µs" / "ns"
```

`mo` is months and `m` (or `min`) minutes. Each unit appears at most
once, in any order; spaces between items are optional; units are
lowercase. `ms`, `us` and `ns` add into the nanoseconds, a whole second
or more of them carried into the seconds: `1500ms` is `PT1.5S`. A
leading `-` makes the whole span negative: `-1d 12h` is `-P1DT12H`.

```text
1y 2mo 3w 4d 5h 6m 7s 500ms 1us 1ns   =   P1Y2M3W4DT5H6M7.500001001S
1h30m                                 =   PT1H30M
```

A refusal names the byte offset it stopped at and what it expected
there, and never quotes the text.

A span converts to an exact length only when it has no years or months
and is not negative; a week is then 7 days and a day 24 hours.

## Applying a span to a date

A span moves a date, or a civil date and time, in three steps:

1. **Years and months**, together, as a number of months. A day past the
   end of the month it lands in becomes that month's last day:
   `2026-01-31` plus `P1M` is `2026-02-28`, and `2024-02-29` plus `P1Y` is
   `2025-02-28`.
2. **Weeks and days**, a week being 7 days.
3. **Hours, minutes, seconds and nanoseconds**, on a civil date and time
   only, carried across midnight: `2026-10-21T23:30:00` plus `PT1H` is
   `2026-10-22T00:30:00`. On a date, a span with any of them is refused:
   a date has no time of day to carry them into.

The steps run in that order whatever order the text wrote the units in,
and the month-end clamp happens once, after the first step: `2026-01-31`
plus `P1M1D` is `2026-03-01`. A negative span runs each step backwards:
`2026-03-31` plus `-P1M1D` is `2026-02-27`. A step that lands outside
the years 0000 to 9999 is refused.

No time zone takes part, so a day on a civil date and time is always 24
hours. An instant takes no span; a program that wants "one month after
this instant" applies the span to the instant's civil date and time in
the zone it means.

## Records and variants

A record with named fields is a map, one key per field; a field that is
absent is omitted, and its schema leaves it out of `required` ("A member
written as null" is the other spelling). A record
of one field written transparently is that field's value. A record with
no fields, written as a unit, is `null`.

A variant (a tagged enum) is a map holding its name under the tag key,
then its fields: `{"type": "Square", "side": 2}`, described with
`oneOf` arms and the tag under `x-variant-tag`. A variant holding one
record writes that record's fields beside the tag:
`{"type": "Circle", "a": 1}`. The schema may also say `"type": "object"`,
as the derive does; a reader takes a tagged `oneOf` as a variant either way
and refuses a value that is not a map.

A record may be **open**: it keeps the keys it declares no name for, and
its schema gives their values' kind in `additionalProperties`. Written
beside a tag, or among the fields of another record, it stays open: the
arm or the outer record says the same `additionalProperties`, and the tag
and the declared keys beside them are never open keys, whatever the open
record holds:

```json
{"type": "object", "x-variant-tag": "kind", "oneOf": [
  {"properties": {"kind": {"const": "done"}, "ticket": {"type": "string"}},
   "required": ["kind", "ticket"],
   "additionalProperties": {"type": "integer"}}]}
```

`{"kind": "done", "ticket": "t", "retries": 2}` answers to it: `retries`
is an open key, `kind` is the tag, and a value of another kind under an
open key is refused. A writer refuses an open key that names the tag or a
declared key.

## A member written as null

Some documents need an optional member there even when it holds nothing
(`#[map(none = null)]` on an `Option<T>`). The key is always written,
holding `null` or the value. The schema lists it in `required`, and its
kind takes null: `"type": ["integer", "null"]`, an `anyOf` with
`{"type": "null"}` for an enumeration or a variant, and `{}` for an open
value:

```json
{"type": "object",
 "properties": {"quota": {"type": ["integer", "null"], "minimum": 0}},
 "required": ["quota"]}
```

A reader takes `null` as nothing and refuses a map without the key, as the
schema does, whatever default the record itself has. A program that edits
such a value writes `null` to empty the member and does not remove it. A
flat store writes no null: see "A value in a flat store".

A member that is always written but may be missing when read
(`#[map(none = null, default)]`) is written the same way. Its schema is not
in `required`, its kind takes null, and its `default` is `null`:

```json
{"type": "object",
 "properties": {"quota": {"type": ["integer", "null"], "minimum": 0,
                          "default": null}}}
```

A reader takes both `null` and a map without the key as nothing, as the
schema accepts both.

## Variants told apart by kind

A variant can also store no name at all, when every alternative is a
different **kind** of value: a string or a map, a number or a list. The
value is the alternative's own value, and a reader picks the
alternative by the value's kind, the same way in every language.

```json
"identity"
{"certificate": "/etc/ssl/c.pem", "key": "/etc/ssl/k.pem"}
```

**No two alternatives are of one kind** (null, boolean, number, string,
bytes, list, map). Alternatives with no value of their own are one
string alternative together, its text one of their names. The schema
is an `anyOf` of the alternatives, so at most one accepts a value:

```json
{"anyOf": [
  {"type": "string", "enum": ["identity", "off"]},
  {"type": "object",
   "properties": {"certificate": {"type": "string"}, "key": {"type": "string"}},
   "required": ["certificate", "key"], "additionalProperties": false}
]}
```

A reader takes the value's kind, finds the one alternative of that
kind and reads the value as it. A value of a kind no alternative has is
refused, naming the kinds that would be accepted, and text naming no
alternative is refused naming the names; neither quotes the value.

**In a flat store**, an alternative that is a string, a number or a
boolean is its text at the field's key, and one that is a map or a list is
its members or positions below it: see "A value in a flat store".

## A value in a flat store

A flat store is `key -> text`: a front end holding nothing else (a form's
fields, a query string, a command line) keeps a whole value in it, and
guatiao-intake's `flatten` and `unflatten` move between the two. Each leaf is
the text its field spells it as ("A value as text"), and the schema says how to
read it back. The same vectors (`crates/guatiao-intake/tests/vectors/flat.json`)
are read by the Rust crate and by each binding.

**The key of a place.** A field is its name; a member of an object is
`owner.member`; a list or tuple element is `owner[0]`; an entry of an open map
is `owner[key]`. A name holding a `.`, a bracket or nothing is `[a.b]` at the
top and `owner[a.b]` below, and a key that would read as a position is quoted
(`owner["1"]`). A variant keeps its discriminant at its own key and its
payload members below it (`auth=password`, `auth.retries=3`).

**A container never writes its own key when it has entries.** Its leaves are
the entries. One holding nothing writes at its own key the text JSON writes for
it: `[]` for a list or tuple, `{}` for an object or open map. So an empty list
and an absent one differ (`Option<Vec<T>>` is `None` or `Some([])`), and
reading takes `[]` or `{}` there as the empty container; any other text at a
container's own key is not read. Null is never written: an optional is a key
that is not there. A member the schema requires and allows to be null ("A
member written as null") therefore has no spelling for its null: `flatten`
writes nothing for it, `unflatten` leaves the member out, and
`validate_texts` asks a top-level one for a value. A front end reading such a
record from a store puts the `null` in itself.

**A union** (an enum told apart by kind) keeps the shape of the alternative its
value is of, so the store's shape names the arm and no discriminant is written:

| the value | the store |
| --- | --- |
| a string, number, boolean or bytes | its text at the field's key |
| a map | the object alternative's members below the key (`tls.certificate`), or its keys (`env[PATH]`) |
| a list | the array alternative's positions below the key (`command[0]`) |
| an empty map or list | `{}` or `[]` at the key, when the union has an object or array alternative |

Reading takes named children as the object alternative and positions as the
array alternative (a store holding both reads the object), `{}` and `[]` at the
key as the empty values, and any other text at the key by the scalar
alternatives in declared order. A value with no flat spelling is refused
(`flatten` answers false): a map or list when no alternative is an object or an
array, a value going to an alternative that is itself a variant or a union, and
a string that is exactly `{}` or `[]` where the union has an object or array
alternative, which would read back as that alternative empty.

**Reading is typed.** `unflatten` reads each leaf by its field's kind, as
`read_text` does: an integer or real is a number keeping its text, a boolean is
a boolean, bytes are decoded from base64, an open value is read as JSON. A text
that does not read as its field's kind is left out of the value, as an
undeclared entry is; `validate_texts` is the check that names it.

## An optional with a written `None`

An optional is normally an absent key. A field can also write its `None`
as a text of its own, so a person (or a form) can say "none" instead of
leaving the key out: `#[map(default = Some(..), none = "never")]` on an
`Option<T>`. The key's value is then one of two things:

```json
"never"
[30, 0]
```

The text is `None`; any other value is the inner type's value, `Some`. An
absent key is the field's declared default. The schema is an `anyOf` of
the one text and the inner kind, and its `default` is the inner value
(or the text, where the default is `None`):

```json
{"anyOf": [{"type": "string", "enum": ["never"]},
           {"type": "array", "prefixItems": [{"type": "integer", "minimum": 0}, ..]}],
 "default": [30, 0]}
```

The inner type must not read a string, since the text could then be one of
its values; guatiao's derive checks this where the kinds are known (a type
described by coqui-builder checks it by trying the text on the inner parser). A stored
null still reads as `None` there; a described type reads null as a key not given,
so the default applies.

## A list of texts

`#[map(as_text)]` on a `Vec<T>` or an `Option<Vec<T>>` writes a list of
strings, each the item's `Display` text, and reads each with its `FromStr`
(`["10.0.0.1", "10.0.0.2"]`). A refusal names the item's index
(`addrs[1]`). The schema is a list of strings, with null too for the
`Option`; an absent key is the field's default, or `None`.

## A secret

A secret is **not a form of its own**. It crosses as the value it holds,
a string, a number or a map, and its schema marks it: the holder's own
schema with two keywords added.

```json
{"type": "string", "writeOnly": true, "x-sensitive": true}
```

`writeOnly` is JSON Schema's "accepted, never handed back", which any
JSON Schema tool understands; `x-sensitive` is this project's "never
print it". A reader takes the value as it would without them.

What honours the marks:

- **Redaction.** `guatiao_schema_redact` in C, and `redact` in Rust,
  Python, Dart, Node, Julia and R, `Redact` in Go and `guatiao.redact` in
  MATLAB and Octave, copy a value with every marked field replaced by a
  placeholder, at any depth: inside a nested record, in every element of
  a list, in a variant's arm. Where the schema stops describing the
  value (a key it does not declare, say), the value is hidden too,
  since nothing says it is not a secret. [Where they
  stand](#where-a-values-secrets-stand) is a question of its own.
- **Writing the secrets back.** A form that showed a redacted value
  returns the placeholder wherever the person left a secret alone.
  `guatiao_schema_unredact` in C, and `unredact` in Rust, Python, Dart,
  Node, Julia and R, `Unredact` in Go, `guatiao.unredact` in MATLAB and
  Octave, `guatiao::unredact` in C++ and `guatiao_unredact` in Fortran,
  take the schema, the submitted value, the stored value and the
  placeholder, and answer the submitted value with every secret position
  (the ones redaction replaces, hidden-for-lack-of-a-description places
  included) holding the placeholder replaced by the value at the same
  position in the stored one. Positions pair by object key, by the arm a
  variant selects, and in a list by the element's name, or by its content
  where elements have none ([below](#a-list-entrys-name)). A secret holding
  anything else was retyped and is kept, and so is any value that is not at
  a secret position. A placeholder at a position the stored value has nothing
  for (a missing key, an entry that pairs with none, another arm, anything in
  a map or a list where a `null` or something else is stored) is refused,
  since nobody can have meant it literally; so is one standing for a block
  that was hidden whole, wherever the schema describes no text that may be
  the placeholder; and so is one whose secret the submitted value would
  show, as when another arm of an `anyOf` describes it now and does not mark
  it. Redacting a value and unredacting the
  unchanged result returns the value. **A schema that marks no destination
  lets a stored secret follow a changed address**: the next section.
- **A form.** The form a schema implies shows a marked text field with
  the `password` widget, masked while it is typed (`new_password` for one
  with [that format](#how-a-text-is-asked-for)).

What a mark does not do: encrypt the value or compare it in constant
time. It says who may see it, and the code that shows, logs or returns
values honours it.

### Where a value's secrets stand

A host that keeps secrets apart from its settings takes each one out when the
settings are saved and puts it back when they are used.
`guatiao_schema_secret_places` in C, `schema::secret_places` in Rust,
`secret_places` in Python, Julia and R, `secretPlaces` in Dart and Node,
`SecretPlaces` in Go, `guatiao.secret_places` in MATLAB and Octave,
`guatiao::secret_places` in C++ and `guatiao_secret_places` in Fortran answer
where they are: every place redaction replaces, and no other, in the document's
order. In C it is a list of maps, which each language reads into a type of its
own holding the same two.

```json
[{"key": "relays[0].key", "declared": true}, {"key": "extra", "declared": false}]
```

| key | what |
| --- | --- |
| `key` | the place, a path in the grammar of `guatiao-intake`, spelled as a validation refusal's `key` is and read by `guatiao_intake_path_get`; empty text for the whole value, which has no path |
| `declared` | `true` where the schema marks a secret; `false` where nothing describes the value: a key not declared, a value no arm takes, a map or a list where a scalar is named |

Both are always there, and no value is. A place that is not declared may be no
secret at all, so a host may decide it by a rule of its own. A place is listed
whatever it holds, a null included; a secret left out is none. A secret that is
a record or a list is one place, and so is a value several arms of an `anyOf`
accept and would hide differently, declared when any of them marks a secret in
it. A name marked `x-secret-name` is no secret and no place.

`crates/guatiao/tests/vectors/secret_places.json` holds the cases every
language is held to.

### A stored secret does not follow a changed destination

Somebody may edit a form without being able to read its password. They
change the host beside it, leave the password as the placeholder, and the
stored password is sent to a host of their choosing. A schema stops this by
marking what decides who receives a secret:

| keyword | on | what it says |
| --- | --- | --- |
| `x-destination: true` | an address, a host, a port, a peer's id, a certificate authority, TLS on or off | what is here decides who receives this entry's secrets; any change counts |
| `x-destination: "origin"` | a field of `format: "uri"` | the same, but only a change of scheme, user, host or port counts; the path, the query and the fragment may change |
| `x-identity: true` | a field of a list's element | this names the element |
| `x-secret-name: true` | an id in a store, an account | this names a secret kept elsewhere; nothing in it is hidden |

Each is read by itself, on the schema an optional wraps and on a member of
an `allOf`, as `x-sensitive` is. A keyword written any other way is no mark.
`"origin"` on a field with another `format`, or none, counts any change.

```json
{"type": "object", "properties": {
  "api_key": {"type": "string", "writeOnly": true, "x-sensitive": true},
  "relays": {"type": "array", "items": {"type": "object", "properties": {
    "name": {"type": "string", "x-identity": true},
    "url": {"type": "string", "format": "uri", "x-destination": "origin"},
    "key": {"type": "string", "writeOnly": true, "x-sensitive": true}}}}}}
```

Here each relay's `url` binds that relay's `key` and no other relay's. A
relay with no `key` of its own is sent the shared one, so its `url` binds
`api_key`.

**The rule.**

1. **An entry** is a list's element, an open map's value, or the whole
   document. A record inside one, a tuple's position and a variant's arm are
   part of it. A bare secret in a list or an open map (`keys: ["..."]`)
   belongs to the entry that holds the list.
2. **A destination binds** the secrets of its own entry, at any depth, and
   those of the entries below it; never those of an entry beside it. An
   entry that holds no secret of its own, outside the entries below it, lets
   its destinations bind the nearest entry above that holds one.
3. **Holding a secret** is a matter of the submitted value, not of the
   schema: something that is not null, not empty and not blank text, which
   a program may trim to nothing. (Blank text is still listed as a secret
   typed.) A placeholder counts where the stored value holds something at
   its pair. A secret's name counts too. A key the schema does not declare
   does not count, though it is bound as a secret is.
4. **It is a change** when a destination that binds a secret in the
   submitted value did not bind it in the stored one, or did with another
   value. So a destination that appears is a change, and one taken out of an
   entry that stays is one too. An entry that is gone sends nothing
   anywhere, and is none. A field left out has its schema's `default`; with
   none, or null, there is no destination. An optional record left out has
   none inside it.
5. **With a bound destination changed, a placeholder is refused**: the
   secret is typed again, or the destination put back. A secret typed new is
   always taken.

A new entry with no secret of its own asks for the shared one again. So do
not mark an address no secret is sent to.

**Any change at all.** A host that cannot rely on a schema's author to mark
every destination puts `x-destination: true` on the whole object, in its own
copy of the schema. Everything in the object then counts: a field with no
mark, and a key the schema does not declare. The cause named is the object's
own path, empty text for the whole document.

**What a marked record or list compares.** Its content, at every depth, with
the secrets in it set aside, wherever the mark is:

- What the schema marks secret and what it marks `x-secret-name` is no part of
  it: typed new, given for the first time or taken out, it leaves the other
  secrets where they are. A name that changed is its own cause, and a secret
  that is marked `x-destination` itself decides by its own mark.
- A declared key left out, one holding nothing and one holding its `default`
  are the same, as [a list entry's content](#a-list-entrys-name) reads them,
  so a form that writes every default back changes nothing. A marked record or
  list that is left out is the same as one that says nothing more; an optional
  one, or a null, is no destination.
- A key the schema does not declare is part of it. A placeholder put back
  there equals what was stored.
- Where the schema does not tell what is in a part, that part is compared
  whole, secrets included: an `anyOf` whose accepting arms would hide
  different parts, a value no arm takes, a list or a map where a scalar is
  named. An `anyOf` value that other arms take than before is a change.

**What `"origin"` compares.** The scheme and the host without regard to
letter case, the user part and the port as written. A default port written
out (`https://h` and `https://h:443`) is a change, and so are two spellings
of one IPv6 address. An address that does not read as
`scheme://[user@]host[:port]` in the characters a URL may hold is compared
whole. `"origin"` is the author's choice to make: on a shared host the path
alone can be another customer's, and there `true` is right.

#### A list entry's name

With `x-identity` on a field of the element, two versions of a list pair by
that field's value: an element deleted or moved touches no other. An element
whose name is missing or empty, or that another element of its list has too,
pairs with nothing, and neither does a renamed one: its placeholders are
refused. A form may keep a row's state by the same mark.

**A list with no such field pairs by content.** An entry's *content* is the
entry as redaction shows it, so no secret is part of it, read this way:

- A declared key left out, one holding nothing (null, or empty text, list,
  map or bytes) and one holding its schema's `default` are the same, so a
  form that writes every default back edits nothing.
- A key the schema does not declare is no part of it. Its value is still a
  secret of the entry and moves with it.

The entries pair in two passes, and everything that does not pair is a new
entry, whose placeholders are refused:

1. **By content**, over the whole list. A content that one stored and one
   submitted entry have pairs those two, wherever they stand. A content that
   several have pairs each with the entry at its own place, only when the
   places those entries stand at are the same in both lists. When they are
   not, the submitted ones that hold no placeholder are left out, since they
   ask for nothing stored; when that does not make the places the same, none
   of them pairs. A bare secret in a list has no content of its own, so bare
   secrets pair while as many stand at the same places, and one typed at the
   end leaves the others theirs.
2. **By place**, only when exactly one stored and one submitted entry are
   left over and both stand at the same place: the one entry edited where it
   is.

With every secret left as the placeholder, and `A1` an entry shown as `A`
whose secret is `1`:

| stored | submitted | answer |
| --- | --- | --- |
| `A1, B2` | `B` | `B` gets 2 |
| `A1, A2` | `A` | refused |
| `A1, A2` | `A, A` | 1 and 2 |
| `A1, A2` | `A, A`, and `A` with a secret typed | 1, 2 and what was typed |
| `X1, Y2` | `Y, Z` | `Y` gets 2, `Z` is refused |
| `X1, Y2` | `Y', X'`, moved and edited | both refused |
| `X1, Y2` | `X', Y` | `X'` gets 1, `Y` gets 2 |
| `A1, A2, B3` | `B, A, A` | `B` gets 3, both `A` are refused |

So a row added anywhere leaves the others' secrets where they are, unless it
is shown like one of them and holds a placeholder or stands before them; and
two entries edited in one submission are both asked for again. In a list
inside another, the outer entries pair first and the inner list pairs within
the pair. Which entries pair never depends on what a stored secret holds, so
no answer tells whether two of them are equal.

Two things this cannot tell: two entries shown alike that changed places
keep each other's secret, and an entry replaced at its place by a new one
that kept the placeholder takes the old one's (a destination mark refuses
that when the destination differs).

The comparison below pairs the same way. An entry that pairs with nothing is
a new one, so each of its destinations is a change: two entries with no
secret of their own, edited in one submission, ask again for the secret above
that they are sent.

#### The refusal, and the comparison alone

A refusal lists **every** secret to type again, in the document's order, so
a form marks every field in one go: a list of maps
`{"key": "relays[0].key", "by": "relays[0].url"}`. Both are paths in the
grammar of `guatiao-intake`, spelled as a validation refusal's `key` is, and
no value is ever in it. `by` is the first destination in the document that
changed. It is left out where the stored value has nothing for the
placeholder. In C it is `out_error` of `guatiao_schema_unredact`, beside
`GUATIAO_ERR_BAD_VALUE`; in Rust `UnredactError::Refused`.

`guatiao_schema_destinations_changed` (Rust `schema::destinations_changed`)
answers the same kind of list and refuses nothing. It holds every secret a
changed destination binds, **typed new or left alone**, every bound secret's
name, every name that changed (its `by` is itself when no destination did),
and every placeholder nothing is stored for. Everything a refusal lists is
in it. Whether the person may use the name they wrote is the host's
question.

#### What stays the host's

- **A changed provider refuses always.** guatiao sees one schema. When the
  form can change the provider the settings belong to, refuse every
  placeholder: the new schema need not even call the key a secret.
- **A secret kept apart from the settings**, under the entry's name in a
  store or behind a reference shown as it is, leaves no placeholder to
  refuse. Mark the reference `x-secret-name` and ask for the comparison.
- **What a path names.** A certificate authority's file replaced in place is
  no change here.
- **Who is asked.** The refusal is for everybody. A host that lets an owner,
  who may read the secret, keep it on a change does not pass through it: it
  asks for the comparison and decides.

`crates/guatiao/tests/vectors/destinations.json` holds the cases every
language is held to.

### Where a secret lives: the wiping allocator

Wiping is a matter of where a value lives, not of its encoding: the wire
bytes of a secret are its value's bytes, and nothing on the wire says
it is one. Every guatiao container records the allocator that made it
and frees every block through that allocator's `free`, which receives
the block's exact size: when a tree is freed, when a growing string,
bytes, list or map leaves its old block behind, and when a tree moves
into another allocator. The **wiping allocator** (C
`guatiao_alloc_wiping`, Rust `Alloc::wiping()`) overwrites each block
with zeros, with stores the compiler keeps, before releasing it. So a
secret built there from its first byte leaves nothing readable behind
in memory guatiao manages.

- **Build it there.** A buffer keeps the allocator that made it: a node
  built elsewhere and stored into a tree that lives in the wiping
  allocator keeps its own.
- **A move leaves nothing behind, whatever the target.** Every move of a
  tree between two allocators (`guatiao_value_make_local`, Rust
  `into_alloc`, `into_local`, `make_local_in`, a kind's answer moving
  into its caller's carrier) overwrites the block it leaves before that
  block's own allocator frees it.
- **A copy of a secret stays a secret.** A copy of a node that lives in
  the wiping allocator (`guatiao_value_clone`, Rust `clone`/`clone_in`,
  a binding's store or copy) is made in the wiping allocator whatever
  allocator was asked for, and a map whose array or any key lives there
  is copied there whole. A kind's answer is the one exception: it moves
  into exactly the allocator its caller carried in.
- **What shows a value hides one that lives there.** `guatiao_value_is_sensitive`
  says whether any part of a tree does; each binding's printing shows
  `[sensitive]` in its place: Rust's `Dump` and `Display`, Python's `repr`
  and `str`, Dart's `toString`, Node's `util.inspect` and `toString()`, Go's
  `String` and Go-syntax formatting, Julia's `show`, R's `print`, `format`
  and `str`, MATLAB and Octave's `disp`, C++'s `operator<<`. **In every
  copy of the library**: a wiping allocator is one whose
  `guatiao_alloc.flags` carries `GUATIAO_ALLOC_WIPES` (1), a bit every
  copy and binding reads, so a library printing an argument the host
  built in the host's wiping allocator shows `[sensitive]` too. Any
  allocator may set the bit, and one that does must overwrite every block
  in its `free`; a bit this build does not know is refused.
- **Wiping on demand.** `guatiao_value_wipe` overwrites every byte a tree
  holds, in whatever allocator, and frees it, leaving null.
- **Your own allocator can wipe too**: a `free` that overwrites the
  `size` bytes it is given before releasing them covers everything
  guatiao frees through it.
- **A document written from, or read into, the wiping allocator leaves
  none of its own.** JSON, TOML and YAML (`guatiao_json_emit`, `_toml_`,
  `_yaml_`, the wire and walker forms, and the Rust `text::*::to_text`) write
  a tree that lives in the wiping allocator, or is built in it, into one block
  of exactly the document's length, copy it into the answer and overwrite it;
  JSON is written by `serde_json` that way, TOML and YAML by this crate
  rather than by their format crates (whose intermediate strings it cannot
  reach), so a TOML document is `key = value` lines with every nested table
  inline (`a = { b = 1 }`) and a YAML one is flow style (`{"a": [1, 2]}`,
  which is YAML as well as JSON); each reads back as the same value. A
  byte string spelled as base64 or a data URI is sized and overwritten the
  same way. The readers overwrite what they hold themselves: an owned
  string, key or byte string a format handed over, the bytes a data URI
  decodes to, and the keys they track to refuse a repeat. **What a format's
  own crate keeps while it parses is its own**: a string with an escape in
  it is built in a buffer `serde_json`, `toml` or `serde-saphyr` frees
  unwiped, so a secret written with `\n` or `\"` leaves such a copy; a
  string with none is handed over as a slice of the document and leaves
  none.
- **A flat store of text is wiped when it held a secret.**
  `guatiao_intake_flatten`, `_unflatten` and `_validate_texts` build a
  `key -> text` store for the call; when the allocator is the wiping one, or
  the value or store holds anything that lives there, every key and text of it
  is overwritten before it is freed, as are the bytes a base64 text decodes to,
  and a text written for an open value is sized before it is written. A Rust
  caller keeping its own store of a secret calls `guatiao_intake::flat::wipe`.
- **What no allocator reaches.** A copy taken out of the tree into a
  language's own string is that language's: an immutable string in
  Python, JavaScript, Dart, Go, Julia, R, MATLAB or Lua cannot be wiped
  at all. Read a secret through a view of the tree's own bytes instead,
  and see each language's page for what it can and cannot wipe. What a
  provider keeps of its own is the provider's.

| language | read-only view of a node's own bytes |
| --- | --- |
| Python | `Ref.reveal()`, a context manager answering a `memoryview` |
| Dart | `Ref.reveal`, a `RevealedBytes` valid during the callback |
| Node | `ref.reveal(fn)`, `fn` receives a `RevealedBytes` |
| Go | `Value.Reveal(func(*RevealedBytes))` |
| Julia | `reveal(f, n)`, `f` receives a `RevealedBytes` |
| R | `reveal(ref, f)`, `f` receives a `guatiao_revealed` |
| MATLAB and Octave | `node.reveal(fn)`, `fn` receives a `guatiao.RevealedBytes` |
| Fortran | `call v%reveal(proc, stat, errmsg)`, `proc` receives the bytes as `character(len=*)` |
| C++ | `reveal(f)` / `try_reveal(f)`, `f` receives a `guatiao::revealed` span |
| Lua | none: a Lua string cannot be wiped |

## Where a value differs

`guatiao_schema_differences` in C, `schema::differences_value` in Rust
and `guatiao.differences` in Python and Dart walk a value with its
schema and list where it departs from the schema's defaults, or from a
second value (the baseline). The answer is a **list of maps**, one per
place, in the order of the path segments compared as text:

```json
[{"path": ["waiting", "per_source"], "key": "waiting.per_source",
  "value": 2, "default": 1}]
```

- `path`: the key segments from the root, a list of strings. A map key
  is one segment whatever it holds, so `env` with the key `a.b` is
  `["env", "a.b"]`.
- `key`: the same path as one line in the path grammar of
  `guatiao-intake` (`tls.ca`, `peers[0].name`, `["a.b"]`), which parses
  back to `path`.
- `value`: what the value holds there. Left out when it holds nothing.
- `default`: what the baseline holds there (the schema's `default` when
  no baseline is given). Left out when it holds nothing.

**What is one place.** An object's declared fields, an open map's keys
and a variant's fields (when both sides name the same arm) are walked, as
are the open keys of an object or an arm.
Everything else is one place, compared whole: a scalar, a **list**
(reported whole, never as `x[0]`), a tuple (an exact length is one), an
enumeration, an untagged union, a variant that changed arm, and a
container that only one side has.

A field a side leaves out reads as its schema `default`, so a field
equal to its default is no difference whether it is written or not; with
no default it stays absent, so an optional field that is set is
reported. A secret is compared as it is and reported as the placeholder
on each side that has a value, and a key the schema does not declare is
reported the same way. Local `$ref`s are followed.

## Why a value was refused

`guatiao_schema_validate` in C (and `validate` in every binding,
`guatiao_intake_validate_texts` for a store of text, the wire receiver's
`detail`) answers a refused value as a **map**. A value the schema does
not accept:

```json
{"key": "name", "expected": "text of at least 20 characters",
 "keyword": "minLength", "limit": 20,
 "message": "field 'name' expects text of at least 20 characters"}
```

- `key`: where, written for a person: a member after a `.`, an element's
  position or an entry's key in brackets (`tls.port`, `peers[1]`,
  `env[HOME]`); the root is `""`.
- `expected`: what would have been accepted, a sentence in English for a
  person.
- `keyword`: the JSON Schema keyword that refused, as the schema spells
  it. An application wording the refusal in its own language reads this
  and `limit`, not `expected`.
- `limit`: that keyword's own value, copied from the schema: a number
  keeping the text that declared it, a string, a list. Left out where the
  keyword has no value a person could be told.
- `message`: `expected` in a whole sentence naming the key.

A key the schema does not declare, where it refuses undeclared keys, is
`{"key", "known", "message"}` instead, `known` the declared keys in
order.

**Of two limits read together, the one broken is named**: `5` against
`{"minimum": 10, "maximum": 20}` is `minimum`, `10`, while `expected`
stays "a number between 10 and 20". A limit that is only that of an integer
type of 32 bits or more is left out of `expected` unless it is the one
broken: `0` against a `u32` of at least 1 expects "a number of at least 1".
A refusal no keyword stands behind
has neither `keyword` nor `limit`: a tree nested past the depth bound, an
allocator that could not hold the value, a field whose schema declares no
kind, a value under an open schema (`{}`) whose text starts like JSON and
is not.

**Nothing a field holds is in the map.** `limit` comes from the schema
alone, never from the value. What the map does tell of the value is where
it was refused: `key` names the entries of an open map and the undeclared
members on the way there, as the value spells them.

| `keyword` | refuses | `limit` |
| --- | --- | --- |
| `type` | a value of another type, or text not spelled as the type | the `type` as written: `"integer"`, `"bytes"`, `["string", "null"]` |
| `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum` | a number outside the bound (a minus sign below a `minimum` of zero is `minimum`'s) | the bound: `10` |
| `multipleOf` | a number that is not a multiple | the step: `5` |
| `minLength`, `maxLength` | text with too few or too many characters (code points) | the length: `20` |
| `pattern` | text the pattern does not match (where the build enforces patterns) | the pattern's text |
| `enum` | a value not in the list | the list |
| `const` | a value other than the constant | the constant |
| `oneOf` | a value no constant of a `oneOf` of constants is | left out |
| `not` | a value the `not` schema accepts | left out |
| `anyOf` | a value no arm accepts | left out |
| `minItems`, `maxItems` | a list with too few or too many items | the count: `2` |
| `uniqueItems` | an element equal to an earlier one (the key names it) | `true` |
| `items` | a tuple longer than its `prefixItems` under `items: false` | left out |
| `additionalProperties` | a member an object does not declare, under `additionalProperties: false` (the key names it) | `false` |
| `propertyNames` | a key of a map its key schema refuses | left out |
| `required` | a missing member (the key names it) | the member's name |
| `x-variant-tag` | an object whose tag names no arm | the names the arms go by, a list |

An element, an entry or a member answers to its own schema, so a list of
integers refusing `"x"` at `ports[2]` is `type`, `"integer"`.

`crates/guatiao/tests/vectors/refusals.json` holds cases of a schema, a
value and the map expected without `message` (`null` for a value that is
accepted); the Rust, Python, Dart and Node suites run them.

## A source's settings

A source file (one that exports `guatiao_source` and declares `source=` in
`guatiao_declares`) declares the settings it accepts as a data symbol,
`guatiao_source_settings`: a **JSON Schema object** as UTF-8 text, ended by
a NUL, at most 64 KiB (`GUATIAO_SOURCE_SETTINGS_MAX`). In C:

```c
const char guatiao_source_settings[] =
    "{\"type\": \"object\", \"properties\": {\"note\": {\"type\": \"string\"}}}";
```

`{"type": "object"}` is a source that reads nothing. A file with no such
symbol is refused, as is a declaration that is not terminated within the
cap, not UTF-8, not JSON or not a schema object.

A host reads it **without running the file**: from the file's bytes, as
`guatiao_declares` is read, with nothing mapped and no initialiser run.
`guatiao_registry_source_file_settings(reg, path, alloc, out, err)` in C,
`Registry::source_file_settings` in Rust and each binding's
`source_file_settings` answer the schema as a value, ready for
`guatiao_schema_validate`, a form (`guatiao-intake`) and
`guatiao_schema_differences`. The answer is the declared schema **plus the
registry's own `import_dirs` property** (a list of directories, a relative
one the file's directory's), which the registry takes out of a
configuration before the source sees it. A schema that declares
`import_dirs` itself is refused, since the key is the registry's.

`guatiao_registry_add_source_file` checks the configuration against the
same schema **before it maps the file**: one that does not fit is refused
(`GUATIAO_ERR_BAD_VALUE`, in the schema's words, never quoting a value)
and none of the file's code has run, and the source sees only keys its
schema declares. Each setting the configuration gives at other than its
schema default (`guatiao_schema_differences` against the defaults) is told
as a note with the source's first refresh: the setting's path as the
note's subject, the text `<path> = <value> (default: <default>)` (`(no
default)` when the schema gives none; a secret's value is `[secret]`), and
the detail `{"setting", "value", "default"}` (`default` left out when there
is none).

## A value's display text

`guatiao_value_display` in C, `Display` for `Value` in Rust, `str(ref)` in
Python and `ref.toString()` in Dart write a value as one line of text, for a
report or a log, with no format library in the build. **It is not an
encoding, and its form is not a contract**: it is written and never parsed,
no reader of it exists, and it may change, so do not build on its shape.
Today it is JSON form (a compact JSON writer's text, with bytes as a
`data:;base64,` string and numbers as their own text); the shared vectors in
`tests/vectors/display.json` pin that, and a Rust test compares each
JSON-expressible vector with `guatiao-serde`'s JSON writer, so a change of
form is a deliberate edit of that test. The C function and the bindings
return a string.

What JSON cannot say is shown today as a **bare placeholder, never quoted**,
and never fails; a real string with the text `<not utf-8>` is
`"<not utf-8>"`, so a placeholder cannot be mistaken for it:

| node | printed |
| --- | --- |
| a node, or a map key, in the wiping allocator | `[sensitive]` (a container there without its contents). A sensitive key leaves its value visible, as in `{[sensitive]:"x"}`: the key is the secret and the value need not be |
| absent | `absent` |
| an unknown tag | `<unknown tag N>` |
| text, a number or a map key that is not UTF-8 | `<not utf-8>` (a bad key hides only itself: `{"ok":1,<not utf-8>:2}`) |
| a number whose text is outside JSON's grammar (`NaN`, `+1`, `1e`, empty) | `<not a number>` |
| a node nested 128 levels (`GUATIAO_MAX_DEPTH`) below the one printed | `...` |

The bound keeps the line, and the stack, finite for a hostile tree: a
list nested a thousand deep prints 128 `[`, then `...`, then 128 `]`.

## Values on the wire

The forms above are trees of the eight kinds. To carry a tree as bytes,
over a socket, in a file or through a message queue, it is written in
the **wire encoding**: exact, the same bytes on every platform and
pointer width, and needing nothing but the bytes to read.

```text
value := tag:u8 body
body  := (nothing)                ABSENT 0, NULL 1
       | 0 | 1                    BOOL 2
       | len text                 NUMBER 3 (the JSON number grammar), STRING 4 (UTF-8)
       | len bytes                BYTES 5
       | count value*             LIST 6
       | count (len key value)*   MAP 7 (keys UTF-8, none repeated, in order)
len, count := unsigned LEB128, the shortest form, at most 64 bits
```

A number crosses as its own text, so `1.10` stays `1.10`; bytes cross
as bytes and are never confused with text. A reader refuses, naming the
byte it went wrong at, an unknown tag, a body cut short, a length not in
its shortest form or past 64 bits, text that is not UTF-8, a number
outside the grammar, a bool byte other than 0 or 1, a key repeated in
its map, and anything after the value. Nothing is repaired.

**Channels** give values a meaning: a schema is announced on a channel
before the values sent on it, and a receiver checks every value against
its channel's schema before handing it over.

```text
frame := kind:u8 channel:LEB128 payload
kind  := 0 schema   (payload: a schema, wire-encoded; it replaces any earlier one)
       | 1 value    (payload: a value, wire-encoded)
       | 2 close    (no payload: the channel's schema is forgotten)
```

A frame does not say how long it is: the transport does (a length prefix
on a stream, one datagram, one WebSocket message). A receiver refuses a
frame without changing what it keeps, for one of four reasons, each with
its status:

| refusal | status | what it carries |
| --- | --- | --- |
| malformed: the bytes are not a frame | `GUATIAO_ERR_BAD_VALUE` | the offset of the byte in the frame |
| no schema: a value on a channel nothing was announced on | `GUATIAO_ERR_NOT_FOUND` | the channel |
| not a schema: a schema frame whose value is not a map | `GUATIAO_ERR_WRONG_KIND` | the channel |
| invalid: a value its channel's schema refuses | `GUATIAO_ERR_BAD_VALUE` | the channel, the field and what it accepts |

A refusal never quotes what it was given. The vectors every
implementation runs, values with their bytes, malformed inputs, frames
and a conversation with every refusal, are
[`crates/guatiao/tests/vectors/wire.json`](https://github.com/Boriken-Dev/guatiao/blob/main/crates/guatiao/tests/vectors/wire.json).

| | one value | frames | receiving |
| --- | --- | --- | --- |
| C | `guatiao_wire_encode`, `guatiao_wire_decode` | `guatiao_wire_announce`, `_send`, `_close` | `guatiao_wire_receiver_new`, `_accept` (a `guatiao_wire_event`), `_free` |
| Rust | `wire::to_bytes`, `wire::decode` | `wire::channel::{announce, send, close}` | `Receiver::accept`, `Received`, `WireError` |
| Python | `ref.to_wire()`, `Value.from_wire(data)` | `guatiao.wire.{announce, send, close}` | `wire.Receiver().accept(frame)`; `Malformed`, `NoSchema`, `NotASchema`, `Invalid` |
| Dart | `ref.toWire()`, `Value.fromWire(data)` | `package:guatiao/wire.dart`: `announce`, `send`, `close` | `Receiver().accept(frame)`; the same four, each a `Refused` |
| Node | `ref.toWire()`, `Value.fromWire(data)` | `guatiao/wire`: `announce`, `send`, `close` | `new Receiver().accept(frame)`; the same four |
| Go | `ref.ToWire()`, `FromWire(data)` | `WireAnnounce`, `WireSend`, `WireClose` | `NewReceiver()`, `Accept(frame)`; a `*Refused` |
| Julia | `to_wire(v)`, `from_wire(data)` | `Wire.announce`, `Wire.send`, `Wire.close` | `Wire.Receiver()`, `Wire.accept(r, frame)`; a `Wire.Refused` |
| R | `to_wire(x)`, `from_wire(bytes)` | `wire_announce`, `wire_send`, `wire_close` | `wire_receiver()$accept(frame)`; conditions `guatiao_wire_*` |
| MATLAB, Octave | `v.to_wire()`, `guatiao.Value.from_wire(b)` | `guatiao.wire.announce`, `.send`, `.close` | `guatiao.wire.Receiver().accept(frame)`; `guatiao:<Status>:<refusal>` errors |
| Fortran | `guatiao_to_wire`, `guatiao_from_wire` | `guatiao_wire_announce`, `_send`, `_close` | `guatiao_open_receiver`, `r%accept`; a `guatiao_wire_refusal` |
| C++ | `guatiao::to_wire(v)`, `guatiao::from_wire(bytes)` | `guatiao::wire_announce`, `wire_send`, `wire_close` | `guatiao::receiver().accept(frame)`; an `error` whose detail names the refusal |

In every binding the refusal is also the status's own error, so code
that catches a bad value catches a malformed frame and an invalid value
alike, and code that wants the reason reads the refusal.

## A kind, described

A kind's C header says how to fill its table. Its **description** says
the same as data, so a binding, a code generator or a peer can load the
kind rather than declare it again: the kind's name, its floor hash, and
each slot in table order, with its arguments, its answer, and whether it
is required and whether it can refuse. It is a value, written as JSON in
a file beside the header (`include/<crate>.kinds.json`):

```json
{
  "kinds": [
    {
      "name": "greeter",
      "floor_hash": 2032737757,
      "object": false,
      "doc": "Greets by name.",
      "slots": [
        {
          "name": "greet",
          "required": true,
          "fallible": true,
          "args": [{ "name": "name", "type": "str" }],
          "answer": { "type": "map" }
        },
        {
          "name": "greet_into",
          "required": false,
          "fallible": true,
          "args": [
            { "name": "name", "type": "str" },
            { "name": "listener", "type": "object", "kind": "listener", "pass": "lent" }
          ]
        }
      ]
    }
  ]
}
```

- **The document** is a map whose `kinds` is the list of kinds; a reader
  tells it from one kind by that key, and skips any other key.
- **A kind**: `name` (what a descriptor and a registry call it),
  `floor_hash` (the `<table>_FLOOR_HASH` its header defines), `object`
  (an object kind: its table has `destroy` right after the header), an
  optional `doc`, and `slots`; a kind that grew adds `generations`, one
  hash per generation after the first ([a kind that grew](#a-kind-that-grew)).
- **A slot**: `name` (its field in the table), `required` (a slot every
  provider fills, not null; any other is optional, which a provider may
  leave null; the two come in any order, and the floor hash covers every
  slot, required or not), `fallible` (it ends in `guatiao_provider_error
  *err`), `args` (after `ctx`, in order), `answer` (written through a
  pointer before `err`; absent when there is none), an optional
  `sensitive` (`true`: the answer is a secret, so a caller names the
  wiping allocator in its carrier and keeps the answer there, a text
  answer as a value rather than a language string; absent is `false`;
  every binding honours it: Rust, C, the tables built at run time (so the
  Lua, JavaScript, Rhai, WebAssembly and Python sources), Python, Dart,
  Node, Go, Julia, R, MATLAB and Octave, Fortran and C++, each as its page
  says; a refusal of such a slot carries its message in the wiping
  allocator, and every caller but Rust and C frees those words unread and
  reports the status with `[sensitive]` in their place, a script or
  WebAssembly guest included; what a caller builds from its own data for
  such a slot's arguments is built there too), an optional `since` (the
  generation a slot added after the kind was born came in, from 1; absent
  for a slot it was born with), and an optional `doc`. **`sensitive` is not part of the floor hash**: it
  changes which allocator a caller names, not the table, so a kind keeps
  its hash whether or not a slot is marked.
- **An argument** is `name`, `type`, and for a tree or an object
  `pass`, for records `record` and `layout`. An **answer** is `type`, and
  `kind` for an object.

| `type` | as an argument (C) | as an answer (C) |
| --- | --- | --- |
| `bool`, `i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`, `isize`, `usize`, `f32`, `f64` | the scalar (`isize` is `intptr_t`, `usize` `size_t`) | a pointer to it |
| `str` | `guatiao_str`, UTF-8 text the caller keeps | -- |
| `bytes` | `guatiao_bytes`, the caller's | -- |
| `bytes_mut` | `guatiao_bytes_mut`, the caller's memory, written in place (object kinds only) | -- |
| `records` | `guatiao_records_<record>` by value, `{ <record> *ptr; size_t len; }`: the caller's records of the `repr(C)` struct `record`, lent for the call, every one initialised; the callee may overwrite one, releasing what it held, and never keeps the slice. `layout` is the record's layout number (`RecordLayout::LAYOUT`, a `u32`). On a fallible slot of an object kind only. Only Rust and C carry it | -- |
| `text` | -- | `guatiao_string *`: owned text |
| `value`, `map`, `list` | `pass` says how: `borrowed` (`const guatiao_value *` / `const guatiao_map *` / `const guatiao_list *`, read for the call; a borrowed `value` is always a node, and a caller giving its language's nothing for it sends a null value, which `Option<T>` reads as `None`; only where `nullable` is true may it be a null pointer, no value at all), `taken` (a non-`const` pointer to a tree the callee then owns) or `lent` (a non-`const` pointer to the caller's tree, for the call) | `guatiao_value *` / `guatiao_map *` / `guatiao_list *`, holding a carrier: the answer is built in the allocator it names |
| `object` | `kind` names an object kind; `pass` is `taken` (`guatiao_object` by value: the callee owns it) or `lent` (`const guatiao_object *`, for the call); on a fallible slot only | `guatiao_object *`: the caller owns it; on a fallible slot only |

A `kind` an argument or answer names is found in the same document, or
among kinds the reader already holds. A description is written by
`#[guatiao::kind]` (`<Trait>Vtable::description()`, one kind as compact
JSON); a Rust crate writes its document as `kind_document` of its own kinds
(`&[<dyn Greeter as Kind>::describe, ..]`), which adds every object kind they
reach, from any crate, each once, so the document is self-contained. A kind
crate exports its starting kinds as `pub const KINDS: &[Describe]` beside its
traits, so a consumer writes `kind_document(my_kinds::KINDS)`, and a document
across crates joins each crate's `KINDS`
(`kind_document(&[a::KINDS, b::KINDS].concat())`), and a test can call
`undescribed_kinds(document, Provider::KINDS)` to list the kinds a provider
serves that the document leaves out. A kind
crate writes it with the same switch that writes its header, and a test
compares the committed copy with a fresh one. A
kind that has no trait is written by the language that declares it: Node
reads TypeScript interfaces (`guatiao-kind`, `describeInterfaces`) and
JavaScript classes (`describeKinds`), Python `KindProtocol` classes
(`kinds.describe_kinds`), Dart abstract interface classes (`dart run
guatiao:kind describe`) and Go interfaces (`guatiao-kind -document`),
into the same document. A floor hash it is not given is computed by the
library, `guatiao_kind_floor_hash(kind, alloc, &hash, &why)`, from the
kind as JSON (its `object` and `slots`): the FNV-1a (32-bit) of `provider`
or `object` and every slot in table order, optional ones too, each as
`name(arguments)->answer` spelled as Rust spells them, joined by `;`
(`provider;greet(&str)->Result<Map,ProviderError>;shout(&str)->String`).
An argument is `&str`, `&[u8]`, `&mut[u8]`, a scalar's name, a tree as
`&Value`, `&Map` or `&List` (borrowed), `Option<&Value>` (nullable),
`&mutMap` (lent) or `List` (taken), records as `&mut[R#xxxxxxxx]` (`R` the
record's name, `xxxxxxxx` its layout as eight lowercase hex digits, so a
table built for another layout of it hashes apart), an object as `Object<dynK>` (taken) or `&mutdynK` (lent), where
`K` is the kind's name in PascalCase (split at every character that is
not an ASCII letter or digit); an answer is a scalar, `String`, a tree's
name, `Object<dynK>` or `()`; a fallible one is
`Result<answer,ProviderError>`.
`crates/guatiao-derive/tests/vectors/floor_hash.json` holds kinds as
their description says them, beside the Rust trait declaring the same
slots, that input and the hash: the derive and the library check
themselves against it.

**What no kind may declare** is refused by the library's reader
(`guatiao_kind_document_read`, `guatiao_kind_floor_hash`, and a
provider's carried document), as `#[guatiao::kind]` refuses to declare
it: a kind with no slot (an object kind's `destroy` alone included), a
slot named twice or named `header` (the table's first field), an object
kind's `destroy`, an argument named twice in one slot, `bytes_mut` on a
kind that is not an object kind, `records` on a kind that is not an object
kind or on a slot that is not `fallible`, and an `object`
argument or answer on a slot that is not `fallible` (the object's table is
checked where it arrives, and only a fallible slot can say it was
refused). A describer reading declarations (Node's
TypeScript reader, Go's `-document`, Dart's `describe`) has the library
read each kind it writes, as do Go's `-description` and Dart's
`guatiao:kind DOCUMENT` before they write code. A binding refuses for
itself only a name its own code uses (a remote's method, a keyword; Dart's
generator writes such a slot with a `_` after it instead), and
the same rules where a kind is built with no description to read and
without the library (Node's `kind()` and `kindsOf`, Python's `Kind`, Go's
`-header`, Julia's `@kind`, R's `kind()`, MATLAB's and Octave's
`guatiao.Kind.describe` and `guatiao.write_kinds`). The vectors' `refused`
list holds one kind of each: `by` says whether every reader refuses it or
which bindings do, and `with` the kinds the document holds beside it.

### A kind that grew

A kind grows by appending slots in **generations**. A slot it was born
with says no `since`; each slot added later says the generation it came
in, numbered from 1 in table order with none left out, and is optional.
The kind then carries `generations`, the hash of each generation after
the first, in order; a kind that never grew carries neither key, and its
description, table and hash are what they were.

```json
{
  "name": "shelf",
  "floor_hash": 1954915229,
  "generations": [663815443],
  "object": false,
  "slots": [
    { "name": "count", "required": true, "fallible": false, "args": [], "answer": { "type": "u64" } },
    { "name": "capacity", "required": false, "fallible": false, "since": 1, "args": [],
      "answer": { "type": "u64" } }
  ]
}
```

**The table.** The header and the slots of generation 0 come first, as
for any kind. Each later generation starts with one pointer-sized word
(`uintptr_t <kind>_generation_<n>` in C, holding `<KIND>_GENERATION_<n>`)
and its slots follow:

```text
struct_size | floor_hash      the header
slot slot slot                generation 0
hash word: generation 1       then its slots
slot slot
hash word: generation 2       then its slots
slot
```

**The hashes.** `floor_hash` is the floor hash over generation 0 alone,
so it does not change when the kind grows. Generation `n`'s hash is the
same FNV-1a input carried on over every slot up to that generation's last,
joined by `;` as before: it stands for everything before it too.
`guatiao_kind_generation_hash(kind, n, alloc, &hash, &why)` computes it
from the kind as JSON, generation 0 being the floor hash; one past the
last answers `GUATIAO_ERR_NOT_FOUND`. A kind declared in Rust is hashed as
its trait spells it, and a description says `value` for a type of the
kind's own and `lent` for any object: a reader takes a document's
`floor_hash` and `generations` as they stand and does not compare them with
hashes computed from its slots. The vectors' `generations` list
holds kinds that grew (one an object kind), with each generation's input
(`spelled`) and hash.

**Reading a table.** `struct_size` says how far it goes: a table ends
where a generation ends (or past the last one the reader knows), and any
other size is refused, naming the sizes it could have. Of the
generations the reader knows:

| the table | what a reader does |
| --- | --- |
| ends before a generation | takes it; that generation's slots are absent |
| holds the generation's hash in its word | the generation is offered; a null slot in it is absent |
| holds 0 in the word, every slot of the generation null | the generation is not offered: what a table written for an older header holds when built against a newer one |
| holds 0 in the word beside a filled slot | refused, naming the kind and the generation |
| holds another hash in the word | refused, naming the kind and the generation |
| goes on past the reader's last generation | taken; nothing past it is read |

A reader counts the generations the table declares: 1 for one built as
the kind was born, `n + 1` when `n` is the last it offers, counting no
further than its own.

**What is refused in a description**, by the library's reader and the
derive alike: a `since` of 0, a first slot with a `since` (a kind is born
with a slot), a generation number left out, a slot of an earlier
generation after one of a later, a later slot that is `required`, and
`generations` missing, of another length than the slots reach, or present
on a kind no slot of which says `since`. The vectors'
`generations_refused` list holds them with the words.

**Records are Rust's and C's.** A record is a `repr(C)` struct whose
fields a peer may follow (pointers, functions), so only a language that
compiles against the record's own struct can lend or fill one. Every other
reader refuses the kind where it generates or binds it, as one sentence:
``slot `pull` takes records (`Unit`), which only Rust and C carry``. The
kind, not the slot: a table with a hole would fail later and further away.
A kind with a slot that takes or answers an object of a refused kind is
refused with it, naming both: `` `converter` opens a `run`: `` and the other's
sentence; the document's other kinds are not. That is every binding but
Rust and C (Python, Node, Dart, Go, Julia, R, MATLAB and Octave, Fortran,
and C++, which includes the C header and calls records through it but
declares no kind lending them), the tables built at run time (so the Lua,
JavaScript, Rhai, WebAssembly and Python sources) and the remote source and
server.

**A record's layout number** is FNV-1a (32-bit) over its fields in order,
each `name:type`, joined by `,`: a type is `i8` to `i64`, `u8` to `u64`,
`usize`, `isize`, `f32`, `f64`, `ptr` for any pointer, `fn` for an
optional function pointer, `[N]` before an array's element (`[4]u16`), and
`{xxxxxxxx}` for a nested record's own number in eight lowercase hex
digits. Offsets are not hashed: both sides share a process, where the
platform's C rules give the same fields the same offsets, so one number
serves 32-bit and 64-bit. A pointer is an address alone (a Rust pointer to a
slice or a `dyn` trait is refused) and `ptr` whatever it points at: a table
both sides call through needs a size or a number of its own.
`#[derive(guatiao::RecordLayout)]` computes it; C writes it as the kind's
header gives it.

A provider carries the same document in its descriptor
(`guatiao_provider_info.kind_descriptions`, JSON text): the kinds it
serves and every object kind their slots take or answer, each once, so a
host binds them with no file. `#[derive(Provider)]` writes it, as do
guatiao-bridge for the providers a language bridge declares and
guatiao-source-remote for a peer's providers (from the descriptions its
catalog lists); a provider written by hand may leave it empty. A host reads it parsed with
`guatiao_registry_kind_descriptions` (ABSENT when the provider carries
none), `Provider::kind_descriptions` in Rust, `kindDescriptions` in Node
and Dart and `kind_descriptions` in Python.

## A library manifest

A library one of guatiao's sources serves (a Python module, a JavaScript
package, a Lua module, a Rhai script, a WebAssembly module) is described
by a manifest the source reads without running anything, beside or above
the library's code. The examples below are TOML.

**The name** is `<name>.guatiao`, optionally followed by a major and a
minor, `<name>.guatiao.<major>` or `<name>.guatiao.<major>.<minor>`, like a
versioned shared object: `greeters.guatiao`, `greeters.guatiao.2`,
`greeters.guatiao.2.1`. `<name>` is not empty, each number is one or more
ASCII digits, and the match is case-sensitive. `greeters.guatiao.bak`,
`greeters.guatiao.2.1.3`, `greeters.guatiao.cfg` and `greeters.guatiao.toml`
are not manifests. When the manifest states a `version`, its major (and its
minor, when the name has one) must equal the name's numbers, or the manifest
is broken, naming both; with no `version`, or no number in the name,
nothing is compared. The name never chooses the format.

**The format** is read from the first line. After one leading UTF-8 byte
order mark is skipped, a first line that starts with `#!` names the format
by its last whitespace-separated word, taken after the last `/` or `\`, with
leading dots dropped, compared without regard to ASCII case: `toml`, `json`
or `yaml` (`#!toml`, `#!/usr/bin/env yaml`, `#!.JSON`). That line, and its
line end, are removed before the rest is parsed. A name that is none of the
three makes the manifest broken. A document with no such first line is TOML.
A reader reports a parse error's line counting the removed line as line 1.
A key repeated in one table or object is refused in all three formats, and
the manifest is broken.

```toml
type = "python"              # the source that serves it
module = "greeters"          # the library's id
version = "1.0.0"            # optional: else read from the code
kinds = ["greeter"]          # every kind its providers serve
paths = ["."]                # where its code is, relative to this file
```

| key | holds |
| --- | --- |
| `type` | required text: the source that serves it, as the source declares itself (`source=<type>`): `python`, `js`, `lua`, `wasm` or `rhai`; `remote` describes a peer (below) |
| `module`, or `name` for `js` | required text, not empty: the library's id |
| `version` | optional text: without it the source reads the version from the code, as its page says |
| `kinds` | a list of text: every kind its providers serve |
| `paths` | a list of text, relative to the manifest's directory, `["."]` when absent: where the code is; editing a code file under them is what a refresh notices |
| anything else | the source's own (`main` for `js`) |

A source finds manifests in each directory its configuration's `dirs`
names and in their immediate subdirectories, and in the files its
`manifests` names. It reads those of its own `type` and passes over those
of another type above without a word, so one directory may hold
libraries for several sources. A manifest with no `type`, or a type none
of them serves, is listed as a library that does not open, in words
naming the file: a host that adds several sources over its directory
hears of it from each.

### A peer

A manifest of `type = "remote"` describes a peer that guatiao-source-remote
reaches, rather than a library: a device or a process serving providers
over [guatiao's remote protocol](remote.md).

```toml
type = "remote"
name = "lab-printer"             # the peer's name
connect = "tcp://192.0.2.5:7000" # where it listens, and by which transport
security = "none"                # no TLS: the key proved both ways
key_file = "lab-printer.key"     # the pre-shared key, relative to this file
```

| key | holds |
| --- | --- |
| `name` | required text, not empty and holding no `/`: the peer's name. Its libraries and providers are served as `<name>/<id>` |
| `connect` | required text: `tcp://host:port`, `ws://host:port/path`, `tls://host:port`, `local://name`, `shm://name` or `rdma://host:port` |
| `security` | text: `none`, `server-tls` or `mutual-tls` ([which a scheme runs](remote.md#security)); when absent, the source's configuration's, else `none` for `local://` and `shm://` and `mutual-tls` for a network transport; `trust`, its former name, is refused with what to write now |
| `key_file` | text, relative to the manifest's directory: a file holding the pre-shared key (`none`, and server TLS when the server asks for it) |
| `token_file` | text, relative to the manifest's directory: a file whose text is the token the client presents when its server requires one (server TLS and mutual TLS). A byte order mark and one last line end (`\n` or `\r\n`) are not the token's; a token empty or only white space is refused |
| `pins` | list of text: the fingerprints (`sha256:<hex>`) of the peer's certificate TLS trusts |
| `roots` | text: `platform` (the operating system's certificate authorities), or a CA bundle relative to the manifest's directory: also trust the peer's certificate when one of them issued it for the host in `connect` |
| `policy` | table: the TLS policy, coqui-peer-tls's text form version 1 ([the keys](remote.md#mutual-tls)) |
| `identity_file`, `state_dir` | text, relative to the manifest's directory: the identity this host presents to the peer over TLS, a PEM file or a directory holding `identity.pem` |
| `timeout_ms`, `max_frame`, `max_calls` | whole numbers: a call's wait (`0` for as long as the link lives) and the link's bounds |
| `rdma_device` | text: the RDMA device `rdma://` goes through |
| `plain_beyond_loopback` | boolean: `true` lets a `ws://` `connect` name a host beyond this machine, with nothing encrypted (default `false`) |

Nothing else: a manifest naming `key` or `token` is refused, since a
secret in a search path is a credential anyone reading the directory
holds, as is one naming `child` (a manifest describes a peer that
listens; a child the host starts is the host's own configuration) and
one naming a key not listed here. Keys the manifest leaves out are taken
from the source's configuration; a manifest's `key_file` or `token_file`
replaces the source's `key` or `token`. Its stamp is its content and the
path and content of the key file, the token file, the identity file and
the CA bundle the peer uses: a change to any is a new peer.

## A source's note

What a source wants its host to see that is neither a refusal nor a skip
(a setting given at other than its default, say) is a map:

```json
{"subject": "lab", "text": "differs from the modern profile: allow_resumption = true (modern: false)",
 "detail": {"setting": "allow_resumption", "value": "true", "modern": "false"}}
```

| key | holds |
| --- | --- |
| `text` | required, non-empty text: the words for a person |
| `subject` | optional text: the part of the source it concerns (a peer, a setting); absent or empty for the source as a whole |
| `detail` | optional map: what a program reads instead of the words, keys of the source's choosing, as its page documents them |

A source answers every note it has after each listing, a failed one
too, as a list of these maps (in C, `guatiao_source_info`'s `notes`
slot; in Rust, `Source::notes`). An entry that is not one, or a failed
answer, is reported as a refusal; the other entries still count. A
refresh reports each note once, the first time its source answers it,
in its answer's `notes` with the source's name beside it
(`{"source", "subject", "text", "detail"}`, `subject` empty and `detail`
an empty map when the source gave none), and not again while the source
keeps answering it: one that goes and comes back is told again, and one
an answer repeats is told once. Two notes are the same note when their
subject, text and detail are equal, so a source keeps them stable (no
counters or times in either). A failed answer leaves the notes told
standing.
The answer has no `notes` when there is none to tell. Every binding's
`refresh` hands this list over as data in its own idiom. Showing or
logging a note is the host's.

guatiao-source-remote tells a note per setting its TLS policy has that
differs from modern (detail `setting`, `value`, `modern`), guatiao-source-py one
while the environment reaches its interpreter (subject `isolation`) and
one when `home` was not applied (subject `home`); each source's page
documents its notes.

## In C, C++, Python, Dart, Node, Go, Julia, R, MATLAB, Octave and Fortran

Each text form above has C functions that read it into a plain struct,
write it back from one, and rewrite text in its canonical spelling, all
declared in `guatiao.h`; the C++, Python, Dart, Node, Go, Julia, R,
MATLAB/Octave and Fortran bindings call the same functions, so every grammar has one implementation. A refusal is
`GUATIAO_ERR_BAD_VALUE` with a `guatiao_text_error` that names the byte
offset and what was expected there. `guatiao_date_add_span` and
`guatiao_datetime_add_span` apply a span, and `guatiao_duration_read`
reads an exact length in any of its three spellings.

| form | C | C++ | Python | Dart | Node | Go | Julia | R | MATLAB, Octave | Fortran |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| a date | `guatiao_date` | `guatiao::date` | `datetime.date` | `PlainDate` | `PlainDate` | `civil.Date` | `Dates.Date` | `Date` | `guatiao.Date` | `guatiao_date` |
| a time of day | `guatiao_time` | `guatiao::time_of_day` | `datetime.time`, no `tzinfo` | `PlainTime` | `PlainTime` | `civil.Time` | `Dates.Time` | `civil_time` | `guatiao.TimeOfDay` | `guatiao_time` |
| a civil date and time | `guatiao_datetime` | `guatiao::date_time` | `datetime.datetime`, no `tzinfo` | `PlainDateTime` | `PlainDateTime` | `civil.DateTime` | `Dates.DateTime` | `civil_datetime` | `guatiao.DateTime`; MATLAB's `datetime` with no zone, written | `guatiao_datetime` |
| an instant | `guatiao_timestamp` | `guatiao::timestamp`; a `std::chrono` time point | `datetime.datetime` in UTC | `DateTime`, `isUtc` | `Date` | `time.Time` in UTC | `Guatiao.Timestamp` | `instant`, `POSIXct` | `guatiao.Timestamp`; MATLAB's `datetime` with a zone, written | `guatiao_timestamp` |
| an exact length | a list of two numbers | `guatiao::length`; a `std::chrono` duration | `datetime.timedelta` | `Duration` | `{ seconds: bigint, nanoseconds }` | `civil.Length`, `time.Duration` | `Guatiao.Length`, a `Dates.FixedPeriod` | `exact_length`, `difftime` | `guatiao.Duration`; MATLAB's `duration`, written | `guatiao_length` |
| a span | `guatiao_span` | `guatiao::span` | `guatiao.time.Span` | `Span` | `Span` | `civil.Span` | `Guatiao.Span`, `Dates.CompoundPeriod` | `span` | `guatiao.Span` | `guatiao_span` |

What a mapping loses, and what happens then:

- **Below a microsecond.** Python's `datetime`, `time` and `timedelta`
  and Dart's `DateTime` and `Duration` count microseconds. Reading a form
  into one of them drops the nanoseconds below a microsecond, toward the
  past; writing one back is exact. JavaScript's `Date` counts
  milliseconds, so an instant read into one drops what is below a
  millisecond the same way, as does a civil date and time read into
  Julia's `Dates.DateTime`; R's `POSIXct` is a double, written to the
  microsecond. `PlainTime`, `PlainDateTime`, every `Span`
  class, Node's exact length, every Go type, Julia's `Dates.Time`,
  `Timestamp`, `Span` and `Length`, R's `civil_time`, `civil_datetime`,
  `instant` and `span`, every `guatiao` time class in MATLAB and Octave,
  every C++ and Fortran type and every C struct keep the nanoseconds; MATLAB's own `datetime` and
  `duration` are written to the nanosecond they hold.
- **The year 0000.** Python's `datetime.date` and `datetime.datetime`
  start at year 1, so reading a date, a civil date and time or an
  instant in year 0000 into one raises `ValueError`. Dart, Node, Go,
  Julia, R, MATLAB, Octave, Fortran, C++ and C hold it.
- **Long exact lengths.** `timedelta` stops at 999999999 days and Dart's
  `Duration` at 2^63 - 1 microseconds (about 292471 years), and Go's
  `time.Duration` and Julia's `Dates.Nanosecond` at 2^63 - 1 nanoseconds
  (about 292 years); a longer length raises, or answers an error, rather
  than wraps, and Go's `civil.Length` and Julia's `Guatiao.Length` hold
  every one. An R number holds whole numbers exactly to 2^53, so R's
  `exact_length` and `span` keep a length or a unit past that as its exact
  text; `guatiao.Duration` and `guatiao.Span` in MATLAB and Octave, whose
  numbers are doubles, refuse one. Fortran's `guatiao_length` holds every one, its
  seconds an unsigned count in an int64's bits, as C++'s `guatiao::length` holds them; a
  `std::chrono` time point or duration answers BAD_VALUE for one its clock cannot hold. An exact
  length is never negative, so a negative
  `timedelta`, `Duration` or Julia period is refused when written.
- **An offset.** An instant read into any type is in UTC: the offset it
  was written with is not kept, as the canonical text does not keep it.

Dart has no type for a date or a time of day alone, and its `DateTime` is
always either UTC or the machine's own zone, which would move a civil
time that a daylight-saving change skips; hence the three `Plain`
classes, named after JavaScript's Temporal. Node's own `Date` has the same
two limits, and Temporal is not in Node 22 or 24, so the Node binding has
the same three classes. A span's units are `bigint` there, as a signed
64-bit unit can be larger than a `number` holds exactly. Go's `time`
package has no date or time of day alone either, so the Go binding's
`civil` package holds them, beside `time.Time` for an instant; each is its
text in a value. Julia's `Dates` has a date, a time of day and a civil date
and time but no instant apart from them, so the Julia binding writes a
`Dates.DateTime` as a civil date and time and has `Timestamp` for an
instant. Base R has a date and an instant (`POSIXct`, a double of
seconds) and neither a time of day nor a civil date and time, so the R
binding has `civil_time` and `civil_datetime`, and `instant` for an
instant to the nanosecond. Octave has no date or time type at all and
MATLAB's `datetime` is a double of milliseconds, so the MATLAB and Octave
binding has a class per form, each checked by the C functions; a MATLAB
`datetime` or `duration` is written in the form it holds. Fortran has no
date or time type, so the Fortran binding's `guatiao_civil` module has a
derived type per form, read and written by the C functions.

A secret is the value it holds in every language; what each offers is
redaction, `guatiao_schema_redact`, `guatiao.redact` in Python, MATLAB
and Octave, `redact` in Dart, Node, Julia and R, `guatiao.Redact` in
Go, `guatiao::redact` in C++ and `guatiao_redact` in Fortran, with a
placeholder of the caller's choosing. Each has an `unredact` beside it
that puts the stored secrets back into a submitted form.

## In Rust

The `guatiao` crate implements every form above for these types, under
`ToValue`, `FromValue` and `Schema` and the derives. A type that speaks
serde (`toml::Table`, `serde_json::Value`, a type of your own) crosses
through `guatiao-serde`'s `Serde<T>` wrapper or its `adapt` modules, in
serde's data model.

| form | Rust types |
| --- | --- |
| any value, map, list, text, number, bytes | `Value`, `Map`, `List`, `Text`, `Number`, `Buffer` |
| a character | `char` |
| a sequence | `Vec<T>`, `VecDeque<T>`, `[T]`, `Box<[T]>`, `Arc<[T]>`, `Rc<[T]>` |
| a set | `BTreeSet<T>`, `HashSet<T>` |
| a fixed array, a tuple, nothing | `[T; N]`, tuples of 1 to 12, `()` |
| maps keyed by data | `BTreeMap<K, V>`, `HashMap<K, V>` with `K: MapKey` |
| a path | `PathBuf`, `Path`, `Box<Path>`, `Arc<Path>`, `Rc<Path>` |
| addresses | `IpAddr`, `Ipv4Addr`, `Ipv6Addr`, `SocketAddr`, `SocketAddrV4`, `SocketAddrV6` |
| non-zero integers | every `NonZero*` |
| a date, a time of day, a civil date and time | `guatiao::Date`, `guatiao::Time`, `guatiao::DateTime` |
| an instant | `guatiao::Timestamp`, `std::time::SystemTime` |
| a secret | `guatiao::Secret<T>`, holding any `T` above |
| an exact length | `std::time::Duration` |
| a span | `guatiao::Span` |
| the same as `T` | `Box<T>`, `Arc<T>`, `Rc<T>`, `Cow<'_, T>`, `&T` |
| a variant told apart by kind | an enum deriving the three with `#[map(untagged)]` |
