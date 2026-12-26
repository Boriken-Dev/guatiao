// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! JavaScript's nothing given for a value a slot borrows: a null value, which an
//! `Option<T>` reads as `None`, and no value at all where the slot is
//! nullable; and the same nothing received.
extern crate alloc;

use alloc::sync::Arc;

use guatiao::library::{Candidate, Host, LocalLibrary, Object, ProviderError, Registry, Source};
use guatiao::{List, Map, Value};
use guatiao_bridge::BridgeSource;
use guatiao_libffi::Libffi;
use guatiao_source_js::JsEngine;

/// What the host holds and the script calls.
#[guatiao::kind(object)]
pub trait Keeper: Send {
    /// Described as a plain borrowed value: nothing is a null value.
    fn keep(&mut self, value: Option<i64>) -> Result<String, ProviderError>;
    /// Described as nullable: nothing is no value at all.
    fn keep_if(&mut self, value: Option<&Value>) -> Result<String, ProviderError>;
}

/// What the script serves: it is handed a `Keeper` to call.
#[guatiao::kind]
pub trait Asker: Send + Sync {
    /// Gives the keeper nothing and a number, each way: what it said.
    fn ask(&self, keeper: Object<dyn Keeper>) -> Result<String, ProviderError>;
    /// Whether the script was given nothing.
    fn given(&self, value: Option<&Value>) -> Result<bool, ProviderError>;
}

struct Says;

impl Keeper for Says {
    fn keep(&mut self, value: Option<i64>) -> Result<String, ProviderError> {
        Ok(value.map_or_else(|| "none".to_string(), |n| n.to_string()))
    }
    fn keep_if(&mut self, value: Option<&Value>) -> Result<String, ProviderError> {
        Ok(match value {
            None => "nothing".to_string(),
            Some(v) => format!("{:?}", v.tag()?),
        })
    }
}

struct Held(Arc<BridgeSource<JsEngine>>);

impl Source for Held {
    fn list(&self, host: Host) -> Result<Vec<Candidate>, ProviderError> {
        self.0.list(host)
    }
    fn open(&self, host: Host, id: &str) -> Result<LocalLibrary<'static>, ProviderError> {
        self.0.open(host, id)
    }
    fn close(&self, id: &str, stamp: &str) {
        self.0.close(id, stamp);
    }
}

#[test]
fn nothing_given_for_a_value_is_a_null_value_and_none_where_it_may_be_null() {
    let dir = std::env::temp_dir().join(format!("guatiao-js-nothing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let document = dir.join("asker.kinds.json");
    let kinds = format!(
        "{{\"kinds\":[{},{}]}}",
        AskerVtable::description(),
        KeeperVtable::description()
    );
    std::fs::write(&document, &kinds).expect("written");
    std::fs::write(
        dir.join("asker.js"),
        format!(
            r#"
import {{ Provider }} from 'guatiao/provide';
import {{ kindsOf }} from 'guatiao/kinds';

const {{ asker }} = kindsOf({kinds});

export class Asks extends Provider {{
  static kinds = [asker];
  ask(keeper) {{
    try {{
      return [keeper.keep(null), keeper.keep(7), keeper.keepIf(null), keeper.keepIf(7)].join(' ');
    }} finally {{
      keeper.destroy();
    }}
  }}
  given(value) {{ return value === null || value === undefined; }}
}}
"#
        ),
    )
    .expect("written");
    std::fs::write(
        dir.join("asker.guatiao"),
        "type = \"js\"\nname = \"asker\"\nversion = \"1.0.0\"\nmain = \"asker.js\"\nkinds = [\"asker\"]\n",
    )
    .expect("written");
    let text = |path: &std::path::Path| {
        let mut list = List::new();
        list.push(path.display().to_string().as_str());
        list
    };
    let mut config = Map::new();
    config.set("dirs", text(&dir));
    config.set("kinds", text(&document));
    let mut registry = Registry::new("nothing-host", "1.0");
    let source = Arc::new(
        BridgeSource::<JsEngine>::pinned(
            registry.host(),
            guatiao_bridge::BridgeSettings::from_map(&config)
                .expect("settings the source declares"),
            "nothing",
        )
        .expect("the engine starts")
        .with_mechanism(Arc::new(Libffi)),
    );
    registry.add_source("scripts", Held(source)).expect("added");
    let changed = registry.refresh();
    assert!(changed.refused.is_empty(), "{changed:?}");
    let asker = registry
        .offers::<dyn Asker>()
        .next()
        .expect("the script's asker")
        .shared()
        .expect("an instance");
    assert_eq!(
        asker.ask(Says.into_object()).expect("asked"),
        "none 7 nothing GUATIAO_NUMBER"
    );
    assert!(asker.given(None).expect("answered"));
    assert!(!asker.given(Some(&Value::from(7))).expect("answered"));
    drop(asker);
    drop(registry);
    let _ = std::fs::remove_dir_all(&dir);
}
