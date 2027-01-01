// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The path grammar: what parses, what does not, and where it says the
//! trouble is.
//!
//! Every malformation is refused **at its byte offset**, the same
//! contract the wire decoder has, because a path comes from a command
//! line or a stored record and "that path is wrong" without a position is
//! a bug report nobody can act on.
extern crate alloc;

use alloc::borrow::Cow;

use guatiao::{List, Map, Value};
use guatiao_intake::path::{self, PathError, Segment};

fn segments(text: &str) -> Vec<Segment<'_>> {
    path::parse(text)
        .unwrap_or_else(|e| panic!("`{text}` should parse: {e}"))
        .segments()
        .collect()
}

fn field(name: &str) -> Segment<'_> {
    Segment::Field(name)
}

fn key(text: &str) -> Segment<'_> {
    Segment::Key(Cow::Borrowed(text))
}

/// The charter's own example, segment by segment.
#[test]
fn the_shape_the_charter_asked_for() {
    assert_eq!(
        segments("agent[1].name[name2].value"),
        [
            field("agent"),
            Segment::Index(1),
            field("name"),
            key("name2"),
            field("value"),
        ]
    );
}

#[test]
fn one_field_is_a_path() {
    assert_eq!(segments("host"), [field("host")]);
}

/// A bracket may open a path, for a value that is a list or a map at its
/// root. A schema's root is an object, so this is for walking a value.
#[test]
fn a_path_may_start_with_a_bracket() {
    assert_eq!(segments("[0].host"), [Segment::Index(0), field("host")]);
}

/// Digits with no leading zero are a position. Everything else in brackets
/// is a key, and a key is never read as a position.
#[test]
fn what_counts_as_an_index() {
    assert_eq!(segments("a[0]"), [field("a"), Segment::Index(0)]);
    assert_eq!(segments("a[10]"), [field("a"), Segment::Index(10)]);
    assert_eq!(
        segments("a[007]"),
        [field("a"), key("007")],
        "a leading zero makes it a key: `[01]` and `[1]` are different entries"
    );
    assert_eq!(segments("a[00]"), [field("a"), key("00")]);
    assert_eq!(
        segments("a[18446744073709551616]"),
        [field("a"), key("18446744073709551616")],
        "too large for a position, so a key"
    );
    assert_eq!(segments("a[+1]"), [field("a"), key("+1")]);
    assert_eq!(segments("a[ 1]"), [field("a"), key(" 1")]);
    assert_eq!(segments("a[1x]"), [field("a"), key("1x")]);
    assert_eq!(
        segments("a[\"1\"]"),
        [field("a"), key("1")],
        "quoting is what says `a key, never a position`"
    );
}

/// A `.` inside brackets needs no quoting: the `]` already says where the
/// segment ends. A `[`, a `]` or a leading `\"` is what quoting is for.
#[test]
fn a_key_may_hold_a_delimiter() {
    assert_eq!(segments("env[a.b]"), [field("env"), key("a.b")]);
    assert_eq!(segments("env[\"a.b\"]"), [field("env"), key("a.b")]);
    assert_eq!(segments("env[\"a[b]\"]"), [field("env"), key("a[b]")]);
    assert_eq!(
        segments(r#"env["say \"hi\""]"#),
        [field("env"), Segment::Key(Cow::Owned("say \"hi\"".into()))]
    );
    assert_eq!(
        segments(r#"env["c:\\tmp"]"#),
        [field("env"), Segment::Key(Cow::Owned("c:\\tmp".into()))]
    );
}

/// Every refusal, by its kind and its offset.
#[test]
fn every_malformation_says_where() {
    let refused = |text: &str| path::parse(text).expect_err(&format!("`{text}` is not a path"));

    assert_eq!(refused(""), PathError::Empty);
    assert_eq!(refused(".a"), PathError::EmptyField { at: 0 });
    assert_eq!(refused("a..b"), PathError::EmptyField { at: 2 });
    assert_eq!(refused("a."), PathError::EmptyField { at: 2 });
    assert_eq!(refused("a[]"), PathError::EmptyIndex { at: 1 });
    assert_eq!(refused("a[0"), PathError::UnclosedIndex { at: 1 });
    assert_eq!(refused("a]"), PathError::UnexpectedClose { at: 1 });
    assert_eq!(refused("a[\"k]"), PathError::UnclosedQuote { at: 2 });
    assert_eq!(refused("a[\"k\"x]"), PathError::TrailingQuote { at: 5 });
    // The offset is the `\` itself: `a [ " k \ x " ]` puts it at 4.
    assert_eq!(refused(r#"a["k\x"]"#), PathError::BadEscape { at: 4 });
    assert_eq!(refused(r#"a["k\"#), PathError::BadEscape { at: 4 });
    assert_eq!(refused("a[0]b"), PathError::MissingSeparator { at: 4 });
    assert_eq!(refused("a[\"x\"]y"), PathError::MissingSeparator { at: 6 });
    assert_eq!(refused("a.[0]"), PathError::EmptyField { at: 2 });
    assert_eq!(refused("[a[b]"), PathError::UnclosedIndex { at: 0 });
    assert_eq!(refused("x.[a]"), PathError::EmptyField { at: 2 });

    // And the offset is reachable without matching on the variant.
    assert_eq!(refused("a..b").offset(), 2);
}

/// A segment renders as the spelling it parses back from, which is what
/// `flatten` builds a store key out of. A key that would read as
/// something else is quoted, and nothing else is.
#[test]
fn a_segment_renders_as_what_it_parses_from() {
    let render = |s: Segment<'_>| s.to_string();

    assert_eq!(render(field("host")), "host");
    assert_eq!(render(Segment::Index(3)), "[3]");
    assert_eq!(render(key("name2")), "[name2]");
    assert_eq!(render(key("a.b")), "[a.b]");
    assert_eq!(
        render(key("1")),
        "[\"1\"]",
        "or it would read as a position"
    );
    assert_eq!(render(key("")), "[\"\"]");
    assert_eq!(render(key("a[b]")), "[\"a[b]\"]");
    assert_eq!(
        render(key("say \"hi\"")),
        "[say \"hi\"]",
        "only a LEADING quote opens a quoted key, so this one needs none"
    );
    assert_eq!(render(key("\"hi\"")), r#"["\"hi\""]"#, "this one does");

    assert_eq!(render(key("01")), "[01]", "a leading zero is a key already");
    assert_eq!(
        render(key("18446744073709551616")),
        "[18446744073709551616]",
        "too large to be a position"
    );

    // Rendered, then parsed, is the same segment.
    for original in [
        key("1"),
        key("01"),
        key("18446744073709551616"),
        key(""),
        key("a[b]"),
        key("say \"hi\""),
        key("\"hi\""),
        key("a.b"),
    ] {
        let text = format!("x{original}");
        assert_eq!(
            segments(&text)[1],
            original,
            "`{text}` should parse back to what rendered it"
        );
    }
}

/// The path itself keeps the text it was parsed from.
#[test]
fn a_path_keeps_its_text() {
    let parsed = path::parse("agent[1].name").expect("a path");
    assert_eq!(parsed.as_str(), "agent[1].name");
    assert_eq!(parsed.to_string(), "agent[1].name");
}

/// One segment off the front, and the rest as a path of its own: what a
/// sub-form over one field's members needs.
#[test]
fn a_path_splits_into_a_head_and_the_rest() {
    let parsed = path::parse("agent[1].name").expect("a path");
    let (first, rest) = parsed.split_first().expect("a path has a first segment");
    assert_eq!(first, field("agent"));
    let rest = rest.expect("there is more");
    assert_eq!(rest.as_str(), "[1].name");

    let (first, rest) = rest.split_first().expect("still a path");
    assert_eq!(first, Segment::Index(1));
    assert_eq!(rest.expect("one more").as_str(), "name");

    let last = path::parse("name").expect("a path");
    assert_eq!(last.split_first().expect("a segment").1, None);
}

/// A tree three containers deep, walked.
fn tree() -> Value {
    let mut inner = Map::new();
    inner.set("host", "10.0.0.1");
    inner.set("port", 5900i64.to_string().as_str());

    let mut env = Map::new();
    env.set("PATH", "/bin");
    env.set("0", "a key that looks like a position");
    inner.set("env", env);

    let mut agents = List::new();
    agents.push(inner);

    let mut root = Map::new();
    root.set("agent", agents);
    root.into()
}

#[test]
fn walking_finds_what_is_there() {
    let value = tree();
    let at = |text: &str| {
        path::get(&value, path::parse(text).expect("a path"))
            .and_then(|v| TryInto::<&str>::try_into(v).ok())
    };

    assert_eq!(at("agent[0].host"), Some("10.0.0.1"));
    assert_eq!(at("agent[0].env[PATH]"), Some("/bin"));
    assert_eq!(
        at("agent[0].env[0]"),
        Some("a key that looks like a position"),
        "a number applied to a map is that map's key"
    );
    assert_eq!(
        at("agent[0].env[\"0\"]"),
        Some("a key that looks like a position"),
        "and quoting says so outright"
    );
}

#[test]
fn walking_answers_none_for_everything_that_is_not_there() {
    let value = tree();
    let missing = |text: &str| path::get(&value, path::parse(text).expect("a path")).is_none();

    assert!(missing("nothing"));
    assert!(missing("agent[1]"), "past the end of the list");
    assert!(missing("agent[0].host.more"), "a text has no members");
    assert!(missing("agent[0].env[NOPE]"));
    assert!(missing("agent[first]"), "a key applied to a list");
}

/// Writing through a path changes the tree in place, and creates nothing.
#[test]
fn writing_through_a_path_changes_what_is_there() {
    let mut value = tree();
    let at = path::parse("agent[0].env[PATH]").expect("a path");
    *path::get_mut(&mut value, at).expect("it is there") = Value::from(true);
    assert_eq!(
        path::get(&value, at).map(|v| v.tag()),
        Some(Ok(guatiao::Tag::GUATIAO_BOOL))
    );

    let absent = path::parse("agent[0].env[NEW]").expect("a path");
    assert!(
        path::get_mut(&mut value, absent).is_none(),
        "a path names a place; it does not make one"
    );
}

/// A path as deep as its text, which is what a sender controls. This one
/// is far past `MAX_DEPTH`: walking loops, so there is no stack to run
/// out of.
#[test]
fn a_path_deeper_than_any_recursion_would_survive() {
    let depth = 10_000;
    let mut value = Value::from("leaf");
    for _ in 0..depth {
        let mut wrap = Map::new();
        wrap.set("n", value);
        value = wrap.into();
    }

    let text = core::iter::repeat_n("n", depth)
        .collect::<Vec<_>>()
        .join(".");
    let parsed = path::parse(&text).expect("a long path is still a path");
    assert_eq!(parsed.segments().count(), depth);
    assert_eq!(
        path::get(&value, parsed).and_then(|v| TryInto::<&str>::try_into(v).ok()),
        Some("leaf")
    );
}

/// One spelling means one thing: what the grammar does not define is
/// refused rather than read as the near miss it resembles.
#[test]
fn a_near_miss_is_refused_rather_than_read_as_something_else() {
    for text in [
        "a[0]b",
        "a[\"x\"]y",
        "a[0][1]b",
        "a.[0]",
        "a.[b]",
        "[a[b]",
        "[0]x",
    ] {
        assert!(path::parse(text).is_err(), "`{text}` is not a path");
    }

    // And the spellings next to them still are.
    for text in [
        "a[0].b",
        "a[0][1]",
        "a.b[0]",
        "[a][b]",
        "a[\"x\"].y",
        "[0].x",
    ] {
        assert!(path::parse(text).is_ok(), "`{text}` is a path");
    }
}

/// Every text that parses renders to a text that parses to the same
/// segments, so a store key built from segments can be read back.
#[test]
fn what_parses_renders_back_to_the_same_segments() {
    let alphabet = ['a', 'b', '.', '[', ']', '"', '\\', '0', '1', '\u{e9}', ' '];
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut parsed = 0;
    // Miri interprets every step, so it samples rather than sweeps.
    let rounds = if cfg!(miri) { 300 } else { 200_000 };
    for _ in 0..rounds {
        let len = (next() % 12) as usize;
        let text: String = (0..len)
            .map(|_| alphabet[(next() % alphabet.len() as u64) as usize])
            .collect();
        let Ok(path) = path::parse(&text) else {
            continue;
        };
        parsed += 1;
        let first: Vec<_> = path.segments().collect();
        let mut again = String::new();
        for (at, segment) in first.iter().enumerate() {
            if at > 0 && matches!(segment, Segment::Field(_)) {
                again.push('.');
            }
            again.push_str(&segment.to_string());
        }
        let second: Vec<_> = path::parse(&again)
            .unwrap_or_else(|e| panic!("`{text}` rendered as `{again}`, which is refused: {e}"))
            .segments()
            .collect();
        assert_eq!(first, second, "`{text}` rendered as `{again}`");
    }
    assert!(
        parsed > rounds / 20,
        "the generator should reach real paths"
    );
}

/// What refused a value says where, in the spelling this grammar reads, so
/// a form finds the field an error is about: by reading it as its type and
/// by checking it against the schema alike.
#[cfg(feature = "derive")]
#[test]
fn an_errors_path_parses_and_reaches_what_it_is_about() {
    use alloc::collections::BTreeMap;

    use guatiao::schema::{ValidationError, validate_map};
    use guatiao::{FromValue, Schema, ToValue, Value};

    #[derive(ToValue, FromValue, Schema)]
    struct Frontend {
        token: u8,
        limits: BTreeMap<String, u8>,
    }
    #[derive(ToValue, FromValue, Schema)]
    struct Config {
        frontends: Vec<Frontend>,
        named: BTreeMap<String, Frontend>,
        pairs: Vec<Vec<u8>>,
    }
    let schema = Config::schema().unwrap();
    let schema = guatiao::schema::SchemaRef::new(&schema).unwrap();
    let good = || Frontend {
        token: 1,
        limits: BTreeMap::new(),
    };
    for (path, segments) in [
        ("frontends[1].token", 3),
        ("frontends[0].limits[film]", 4),
        ("named[attic].token", 3),
        ("named[a.b].limits[x y]", 4),
        (r#"named["7"].token"#, 3),
        (r#"named["a]b"].limits["\"q\\"]"#, 4),
        (r#"named[""].token"#, 3),
        ("pairs[1][0]", 3),
    ] {
        let mut config = Config {
            frontends: vec![good(), good()],
            named: ["attic", "a.b", "7", "a]b", ""]
                .map(|k| (k.to_string(), good()))
                .into(),
            pairs: vec![vec![1], vec![2]],
        };
        for name in ["film", "x y", "\"q\\"] {
            config.frontends[0].limits.insert(name.into(), 1);
            for frontend in config.named.values_mut() {
                frontend.limits.insert(name.into(), 1);
            }
        }
        let mut value = config.to_value().unwrap();
        *path::get_mut(&mut value, path::parse(path).expect(path)).expect(path) =
            Value::from("not a number");

        let read = Config::from_value(&value).err().expect(path);
        assert_eq!(read.key(), path);
        let checked = validate_map(schema, &value).expect_err(path);
        assert!(
            matches!(&checked, ValidationError::BadValue { key, .. } if key == path),
            "{checked:?}"
        );
        assert_eq!(path::parse(path).expect(path).segments().count(), segments);
    }
}

/// A key nobody declared, inside an entry of an open map or of a list, is
/// told by a path this grammar reads.
#[cfg(feature = "derive")]
#[test]
fn an_undeclared_keys_path_has_its_separator() {
    use alloc::collections::BTreeMap;

    use guatiao::{FromValue, Map, Value};

    #[derive(Debug, FromValue)]
    #[map(deny_unknown_fields)]
    struct Agent {
        #[allow(dead_code)]
        #[map(default)]
        listen: u8,
    }
    #[derive(Debug, FromValue)]
    #[allow(dead_code)]
    struct Host {
        #[map(default)]
        agents: BTreeMap<String, Agent>,
        #[map(default)]
        members: Vec<Agent>,
    }
    #[derive(Debug, FromValue)]
    #[allow(dead_code)]
    struct Config {
        host: Host,
    }
    let within = |key: &str, value: Value| {
        let mut map = Map::new();
        map.set(key, value);
        Value::from(map)
    };
    let agent = || within("lsten", Value::from(1u8));
    let mut members = guatiao::List::new();
    members.push(agent());
    for (host, path) in [
        (
            within("agents", within("a", agent())),
            "host.agents[a].lsten",
        ),
        (
            within("members", Value::from(members)),
            "host.members[0].lsten",
        ),
    ] {
        let refused = Config::from_value(&within("host", host)).unwrap_err();
        assert_eq!(refused.key(), path);
        assert_eq!(path::parse(path).unwrap().to_string(), path);
    }
}
