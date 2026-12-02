// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A guatiao value as a field of a serde type.
//!
//! [`Serde`](crate::Serde) is the other direction: a serde type inside a
//! guatiao value. This is a guatiao [`Value`] inside a serde-derived type,
//! so a type that goes to JSON, TOML or MessagePack can hold a setting
//! whose shape only a provider knows, and hand it to that provider as a
//! value to be read into the provider's own struct.

#![forbid(unsafe_code)]

use core::ops::{Deref, DerefMut};

use alloc::fmt;

use serde::de::DeserializeSeed;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use guatiao::value::alloc::Alloc;
use guatiao::{FromValue, MapError, Value};

use crate::{Presentation, Serializable, ValueSeed};

/// A [`Value`] that serde can carry: the type to name a field with when
/// a `#[derive(Serialize, Deserialize)]` type holds a value.
///
/// ```
/// use guatiao::Map;
/// use guatiao_serde::SerdeValue;
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Serialize, Deserialize)]
/// struct Source {
///     provider: String,
///     settings: SerdeValue,
/// }
///
/// let source: Source =
///     serde_json::from_str(r#"{"provider":"git","settings":{"depth":1}}"#).unwrap();
/// let map: &Map = (&*source.settings).try_into().unwrap();
/// let depth: u32 = map.required("depth").unwrap().try_into().unwrap();
/// assert_eq!(depth, 1);
/// ```
///
/// **The policy is fixed**, because `Serialize` and `Deserialize` take
/// none: a [`Presentation`] of the defaults, with one change made for a
/// human-readable format. There a byte string is written as a
/// `data:;base64,` string and a string of that form reads back as bytes,
/// so every kind of value round-trips; the price is that a text which is
/// itself a data URI reads back as bytes. A binary format (MessagePack,
/// CBOR) carries bytes natively and has no such trade. State a policy of
/// your own with [`Serializable`] and [`ValueSeed`].
///
/// **What survives a round trip.** Null, booleans, text, bytes, lists
/// and maps (keys in the order they were set) exactly. A number that is
/// an integer fitting `i64` or `u64`, or a float, exactly, with integers
/// staying integers and floats floats; one wider than that goes through
/// an `f64`, as through any serde type. For a number's own text use
/// [`text::json`](crate::text::json). An absent value has no spelling
/// and is refused on writing; an `Option<SerdeValue>` field is how a
/// setting is optional. Reading builds through the crate's allocator,
/// and a document nested past `MAX_DEPTH` is refused.
///
/// It dereferences to the [`Value`] it holds.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct SerdeValue(Value);

impl SerdeValue {
    /// Wraps a value.
    pub const fn new(value: Value) -> SerdeValue {
        SerdeValue(value)
    }

    /// The value it holds.
    pub fn into_inner(self) -> Value {
        self.0
    }

    /// The held value read into a [`FromValue`] type, so a provider's
    /// settings decode into the provider's own struct.
    ///
    /// The error names the member that failed, as a derived reader does:
    /// a declared field as `tls.verify`, a position as `hosts[2]`.
    pub fn read<T: FromValue>(&self) -> Result<T, MapError> {
        T::from_value(&self.0)
    }
}

impl fmt::Debug for SerdeValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SerdeValue").field(&self.0).finish()
    }
}

impl From<Value> for SerdeValue {
    fn from(value: Value) -> SerdeValue {
        SerdeValue(value)
    }
}

impl From<SerdeValue> for Value {
    fn from(held: SerdeValue) -> Value {
        held.0
    }
}

impl AsRef<Value> for SerdeValue {
    fn as_ref(&self) -> &Value {
        &self.0
    }
}

impl Deref for SerdeValue {
    type Target = Value;

    fn deref(&self) -> &Value {
        &self.0
    }
}

impl DerefMut for SerdeValue {
    fn deref_mut(&mut self) -> &mut Value {
        &mut self.0
    }
}

/// The presentation a format gets: bytes read back from a data URI where
/// the format is text, and native bytes where it is not.
fn presentation(human_readable: bool) -> Presentation {
    if human_readable {
        Presentation::new().reading_data_uris()
    } else {
        Presentation::new()
    }
}

impl Serialize for SerdeValue {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let how = presentation(s.is_human_readable());
        Serializable::new(&self.0, how).serialize(s)
    }
}

impl<'de> Deserialize<'de> for SerdeValue {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<SerdeValue, D::Error> {
        let how = presentation(de.is_human_readable());
        ValueSeed::with(Alloc::rust(), how)
            .deserialize(de)
            .map(SerdeValue)
    }
}

#[cfg(all(test, feature = "json"))]
mod tests {
    use super::*;
    use guatiao::TryAsRef;
    use guatiao::value::types::{Buffer, List, Map, Number, Text};

    fn sample() -> Value {
        let mut inner = Map::new();
        inner.set("int", 7i64);
        inner.set("big", u64::MAX);
        inner.set("neg", -3i64);
        inner.set("float", Value::try_from(1.5f64).unwrap());
        inner.set("whole_float", Value::try_from(2.0f64).unwrap());
        inner.set("bytes", Buffer::new(&[0, 1, 254, 255]));
        inner.set("text", Text::new("café ☕"));
        inner.set("nothing", Value::null());
        inner.set("yes", true);
        let mut list = List::new();
        list.push(1);
        list.push("two");
        list.push(Value::null());
        let mut map = Map::new();
        map.set("zebra", 1);
        map.set("aardvark", inner);
        map.set("list", list);
        Value::from(map)
    }

    fn assert_same(a: &Value, b: &Value) {
        assert_eq!(a, b, "{a:?} vs {b:?}");
    }

    #[test]
    fn every_kind_round_trips_through_json() {
        let held = SerdeValue::from(sample());
        let text = serde_json::to_string(&held).unwrap();
        let back: SerdeValue = serde_json::from_str(&text).unwrap();
        assert_same(&back, &held);
    }

    #[test]
    fn every_kind_round_trips_through_messagepack() {
        let held = SerdeValue::from(sample());
        let bin = rmp_serde::to_vec_named(&held).unwrap();
        let back: SerdeValue = rmp_serde::from_slice(&bin).unwrap();
        assert_same(&back, &held);
    }

    #[test]
    fn a_map_keeps_the_order_it_was_set_in() {
        let held: SerdeValue = serde_json::from_str(r#"{"z":1,"a":2,"m":3}"#).unwrap();
        assert_eq!(
            serde_json::to_string(&held).unwrap(),
            r#"{"z":1,"a":2,"m":3}"#
        );
    }

    #[test]
    fn an_integer_stays_an_integer_and_a_float_a_float() {
        let held: SerdeValue = serde_json::from_str(r#"[3, 3.0, 3.5]"#).unwrap();
        let list: &List = (&*held).try_into().unwrap();
        let spelled: Vec<String> = (0..3)
            .map(|i| {
                let n: &Number = list.get(i).unwrap().try_as_ref().unwrap();
                AsRef::<str>::as_ref(n).to_string()
            })
            .collect();
        assert_eq!(spelled, ["3", "3.0", "3.5"]);
        assert_eq!(serde_json::to_string(&held).unwrap(), "[3,3.0,3.5]");
    }

    #[test]
    fn a_serde_type_holds_one_before_its_provider_reads_it() {
        #[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
        struct Entry {
            provider: String,
            settings: SerdeValue,
            note: Option<SerdeValue>,
        }
        let text = r#"{"provider":"git","settings":{"depth":1,"url":"x"},"note":null}"#;
        let entry: Entry = serde_json::from_str(text).unwrap();
        // `null` for an `Option` is none, not a held null.
        assert!(entry.note.is_none());
        assert_eq!(
            serde_json::to_string(&entry).unwrap(),
            r#"{"provider":"git","settings":{"depth":1,"url":"x"},"note":null}"#
        );
    }

    #[test]
    fn an_absent_value_is_refused_not_written() {
        assert!(serde_json::to_string(&SerdeValue::new(Value::absent())).is_err());
    }

    #[test]
    fn a_document_nested_too_deep_is_an_error() {
        let deep = format!("{}{}", "[".repeat(5000), "]".repeat(5000));
        // serde_json stops at its own limit first; either way, no overflow.
        assert!(serde_json::from_str::<SerdeValue>(&deep).is_err());
    }
}

#[cfg(all(test, feature = "json"))]
mod read_tests {
    use super::*;

    #[derive(guatiao::FromValue, Debug, PartialEq)]
    struct Tls {
        verify: bool,
    }

    #[derive(guatiao::FromValue, Debug, PartialEq)]
    struct Settings {
        url: String,
        tls: Tls,
    }

    fn held(text: &str) -> SerdeValue {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn settings_read_into_the_providers_struct() {
        let got: Settings = held(r#"{"url":"x","tls":{"verify":true}}"#).read().unwrap();
        assert_eq!(
            got,
            Settings {
                url: "x".into(),
                tls: Tls { verify: true }
            }
        );
    }

    #[test]
    fn a_refusal_names_the_member_it_is_about() {
        let err = held(r#"{"url":"x","tls":{"verify":"yes"}}"#)
            .read::<Settings>()
            .unwrap_err();
        assert_eq!(err.key(), "tls.verify");
        let err = held(r#"{"url":"x","tls":{}}"#)
            .read::<Settings>()
            .unwrap_err();
        assert_eq!(err.key(), "tls.verify");
    }
}
