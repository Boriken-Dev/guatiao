// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The settings a host hands a bridge's source, and the limits in them.

use core::time::Duration;
use std::path::PathBuf;
use std::time::Instant;

use guatiao::Map;
use guatiao::schema::Weakens;
use guatiao::value::convert::TryAsRef;
use guatiao::{FromValue, Schema, ToValue};

use crate::error::{BridgeError, Limit};

/// A list of text under `key` (paths, names), or none when it is absent.
pub fn text_list(map: &Map, key: &str) -> Result<Vec<String>, BridgeError> {
    let Some(value) = map.get(key) else {
        return Ok(Vec::new());
    };
    let list: &guatiao::List = TryAsRef::try_as_ref(value)
        .ok_or_else(|| BridgeError::config(key, "is not a list of text"))?;
    list.iter()
        .map(|v| {
            TryAsRef::<str>::try_as_ref(v)
                .map(str::to_string)
                .ok_or_else(|| BridgeError::config(key, "holds something that is not text"))
        })
        .collect()
}

/// The settings of an engine that reads none of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Schema, FromValue)]
pub struct NoSettings {}

fn reads_libraries(what: &str) -> Weakens {
    Weakens::new(&format!(
        "the source reads libraries from these {what} and runs their code"
    ))
}

/// What a bridge's source is configured with: the keys every bridge
/// shares, and the engine's own beside them.
///
/// A source declares this as the schema of its settings, so a host reads
/// the keys, checks a configuration against them and shows a form before
/// the source runs; a key no one declares is refused.
///
/// | key | holds |
/// | --- | --- |
/// | `dirs` | directories whose manifests, and those of their immediate subdirectories, are libraries |
/// | `manifests` | manifest files, listed as well |
/// | `kinds` | kind description documents (`<crate>.kinds.json`) |
/// | `limits` | [`LimitsSettings`] |
///
/// `dirs` and `manifests` are marked `x-weakens`: what is found there runs
/// as code in the source.
#[derive(Debug, Clone, Default, PartialEq, Schema, FromValue)]
pub struct BridgeSettings<S> {
    /// Directories whose manifests, and those of their immediate
    /// subdirectories, are libraries this source serves.
    #[map(default)]
    #[schema(annotate("x-weakens", reads_libraries("directories")))]
    pub dirs: Vec<String>,
    /// Manifest files, listed as well.
    #[map(default)]
    #[schema(annotate("x-weakens", reads_libraries("files")))]
    pub manifests: Vec<String>,
    /// Kind description documents (`<crate>.kinds.json`) the source serves
    /// providers through.
    #[map(default)]
    pub kinds: Vec<String>,
    /// What a library's code may use; each limit is off until set.
    #[map(default)]
    pub limits: LimitsSettings,
    /// The engine's own settings, beside these.
    #[map(flatten)]
    pub engine: S,
}

impl<S: Schema + FromValue> BridgeSettings<S> {
    /// Reads settings from a configuration map as a host's registry does:
    /// checked against the schema first (a key it does not declare is
    /// refused), then decoded.
    pub fn from_map(map: &Map) -> Result<BridgeSettings<S>, BridgeError> {
        let does_not_fit = |why: &dyn core::fmt::Display| {
            BridgeError::config("configuration", format!("does not fit: {why}"))
        };
        let schema = Self::schema().map_err(|e| does_not_fit(&e))?;
        let inlined = guatiao::schema::inline_refs(&schema).map_err(|e| does_not_fit(&e))?;
        let root = guatiao::schema::SchemaRef::new(&inlined)
            .ok_or_else(|| does_not_fit(&"the schema is not an object"))?;
        let value = guatiao::Value::from(map.clone());
        guatiao::schema::validate_map(root, &value).map_err(|e| does_not_fit(&e))?;
        Self::from_value(&value).map_err(|e| does_not_fit(&e))
    }
}

/// What a bridge's source is running with: [`BridgeSettings`] read into
/// paths and limits, the engine's own settings, and the host the source
/// was started for.
#[derive(Debug, Clone)]
pub struct Config<S = NoSettings> {
    engine: S,
    dirs: Vec<PathBuf>,
    manifests: Vec<PathBuf>,
    kinds: Vec<PathBuf>,
    limits: Limits,
    host: Option<guatiao::library::Host>,
}

impl<S> Config<S> {
    /// The configuration `settings` say.
    pub fn from_settings(settings: BridgeSettings<S>) -> Config<S> {
        let paths = |list: Vec<String>| list.into_iter().map(PathBuf::from).collect();
        Config {
            dirs: paths(settings.dirs),
            manifests: paths(settings.manifests),
            kinds: paths(settings.kinds),
            limits: Limits::from(&settings.limits),
            engine: settings.engine,
            host: None,
        }
    }

    /// The same, reading the kind documents and the libraries' own files
    /// through `host` (`Host::read_file`), as a [`BridgeSource`] does.
    ///
    /// [`BridgeSource`]: crate::BridgeSource
    #[must_use]
    pub fn reading_through(mut self, host: guatiao::library::Host) -> Config<S> {
        self.host = Some(host);
        self
    }

    /// The host the source was started for, which its kind documents are
    /// read through ([`Kinds::load`](crate::Kinds::load)); `None` for a
    /// configuration read on its own.
    pub fn host(&self) -> Option<guatiao::library::Host> {
        self.host
    }

    /// The engine's own settings.
    pub fn engine(&self) -> &S {
        &self.engine
    }

    /// Directories of manifests.
    pub fn dirs(&self) -> &[PathBuf] {
        &self.dirs
    }

    /// Manifest files.
    pub fn manifests(&self) -> &[PathBuf] {
        &self.manifests
    }

    /// Kind description documents.
    pub fn kinds(&self) -> &[PathBuf] {
        &self.kinds
    }

    /// The limits a library's code runs under.
    pub fn limits(&self) -> &Limits {
        &self.limits
    }
}

/// The `limits` key: what a library's code may use, each limit optional
/// and off until set. Setting one only tightens, so none is marked
/// `x-weakens`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Schema, FromValue, ToValue)]
pub struct LimitsSettings {
    /// Operations per call.
    pub operations: Option<u64>,
    /// Memory, in bytes.
    pub memory: Option<u64>,
    /// Time per call, in milliseconds.
    pub time_ms: Option<u64>,
    /// How deep calls nest.
    pub depth: Option<u64>,
}

/// What a library's code may use, from the settings' `limits`. The engine
/// enforces what it can and says which it cannot; a limit hit is a
/// [`BridgeError::Limit`], `GUATIAO_ERR_ALLOC` for memory and
/// `GUATIAO_ERR_INTERNAL` for the rest, named in the error's words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limits {
    /// Operations per call.
    pub operations: Option<u64>,
    /// Memory, in bytes.
    pub memory: Option<u64>,
    /// Time per call.
    pub time: Option<Duration>,
    /// How deep calls nest.
    pub depth: Option<u64>,
}

impl From<&LimitsSettings> for Limits {
    fn from(settings: &LimitsSettings) -> Limits {
        Limits {
            operations: settings.operations,
            memory: settings.memory,
            time: settings.time_ms.map(Duration::from_millis),
            depth: settings.depth,
        }
    }
}

impl Limits {
    /// The key the settings hold them under.
    pub const KEY: &'static str = "limits";

    /// A budget for one call: counts operations and the time spent against
    /// these limits, for an engine that keeps its own count.
    pub fn budget(&self) -> Budget {
        Budget {
            limits: *self,
            spent: 0,
            started: Instant::now(),
        }
    }
}

/// One call's operations and time, against its [`Limits`].
#[derive(Debug, Clone)]
pub struct Budget {
    limits: Limits,
    spent: u64,
    started: Instant,
}

impl Budget {
    /// Counts `n` operations; refuses once the operations or time limit is
    /// passed.
    pub fn spend(&mut self, n: u64) -> Result<(), BridgeError> {
        self.spent = self.spent.saturating_add(n);
        if let Some(at) = self.limits.operations
            && self.spent > at
        {
            return Err(BridgeError::Limit {
                limit: Limit::Operations,
                at,
            });
        }
        if let Some(at) = self.limits.time
            && self.started.elapsed() > at
        {
            return Err(BridgeError::Limit {
                limit: Limit::Time,
                at: u64::try_from(at.as_millis()).unwrap_or(u64::MAX),
            });
        }
        Ok(())
    }

    /// The operations counted so far.
    pub fn spent(&self) -> u64 {
        self.spent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_keys_are_read_and_a_wrong_one_named() {
        let mut map = Map::new();
        let mut dirs = guatiao::List::new();
        dirs.push("libs");
        map.set("dirs", dirs);
        let mut limits = Map::new();
        limits.set("operations", 10u64);
        limits.set("time_ms", 50u64);
        map.set("limits", limits);
        let settings = BridgeSettings::<NoSettings>::from_map(&map).expect("read");
        let config = Config::from_settings(settings);
        assert_eq!(config.dirs(), [PathBuf::from("libs")]);
        assert_eq!(config.limits().operations, Some(10));
        assert_eq!(config.limits().time, Some(Duration::from_millis(50)));

        let mut wrong = Map::new();
        wrong.set("dirs", "libs");
        let e = BridgeSettings::<NoSettings>::from_map(&wrong).unwrap_err();
        assert!(e.to_string().contains("dirs"), "{e}");

        let mut misspelled = Map::new();
        let mut limits = Map::new();
        limits.set("operation", 10u64);
        misspelled.set("limits", limits);
        assert!(
            BridgeSettings::<NoSettings>::from_map(&misspelled)
                .unwrap_err()
                .to_string()
                .contains("operation")
        );

        let mut stray = Map::new();
        stray.set("loud", true);
        assert!(
            BridgeSettings::<NoSettings>::from_map(&stray)
                .unwrap_err()
                .to_string()
                .contains("loud")
        );
    }

    #[test]
    fn what_a_source_reads_libraries_from_is_marked_and_defaults_are_not() {
        let schema = BridgeSettings::<NoSettings>::schema().expect("a schema");
        let inlined = guatiao::schema::inline_refs(&schema).expect("inlined");
        let root = guatiao::schema::SchemaRef::new(&inlined).expect("an object");
        assert!(
            guatiao::schema::weakened(root, &Map::new().into())
                .expect("walked")
                .is_empty()
        );
        let mut map = Map::new();
        let mut dirs = guatiao::List::new();
        dirs.push("libs");
        map.set("dirs", dirs);
        let mut limits = Map::new();
        limits.set("operations", 10u64);
        map.set("limits", limits);
        let marked = guatiao::schema::weakened(root, &map.into()).expect("walked");
        let keys: Vec<String> = marked.iter().map(|w| w.key()).collect();
        assert_eq!(keys, ["dirs"], "limits never weaken");
    }

    #[test]
    fn a_budget_refuses_past_its_limit() {
        let limits = Limits {
            operations: Some(3),
            ..Limits::default()
        };
        let mut budget = limits.budget();
        assert!(budget.spend(3).is_ok());
        let e = budget.spend(1).unwrap_err();
        assert_eq!(
            e,
            BridgeError::Limit {
                limit: Limit::Operations,
                at: 3
            }
        );
        assert_eq!(e.status(), guatiao::Status::GUATIAO_ERR_INTERNAL);
    }
}
