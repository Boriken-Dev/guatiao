// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The settings this source declares: what a host reads before the file
//! is mapped, and checks a configuration against.

use guatiao::{FromValue, Schema, ToValue};

/// How much of the environment the interpreter takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Schema, FromValue, ToValue)]
#[map(rename_all = "lowercase")]
pub(crate) enum Isolation {
    /// What is shipped with the program, nothing from the environment.
    Shipped,
    /// The environment as well, as a `python` started there would.
    Inherit,
    /// Only the configuration's `home` and `paths`.
    Isolated,
}

impl Isolation {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Isolation::Shipped => "shipped",
            Isolation::Inherit => "inherit",
            Isolation::Isolated => "isolated",
        }
    }
}

/// What this source reads beside the settings every bridge shares. The
/// rules between fields (`home` is not taken under `inherit`, and names a
/// directory) are checked when the interpreter starts.
#[derive(Clone, Debug, Schema, FromValue)]
pub(crate) struct PySettings {
    /// Put first on `sys.path` once, when the source is added: where
    /// `guatiao` and shared kind modules are. The interpreter imports and
    /// runs modules from these directories.
    #[map(default)]
    pub(crate) paths: Vec<String>,
    /// How much of the outside the interpreter this file starts takes;
    /// `shipped` when left out. Under `inherit` the interpreter takes its
    /// environment: PYTHONPATH, PYTHONHOME, the other PYTHON* variables and
    /// user site-packages.
    pub(crate) isolation: Option<Isolation>,
    /// The Python installation that interpreter runs from
    /// (`sys.base_prefix`): an existing directory, relative to this file's;
    /// not taken under `inherit`. The interpreter imports and runs modules
    /// from this installation.
    pub(crate) home: Option<String>,
}

#[cfg(test)]
mod tests {
    use guatiao::Map;
    use guatiao_bridge::BridgeSettings;

    use super::*;

    fn differing(config: &Map) -> Vec<String> {
        let schema = BridgeSettings::<PySettings>::schema().expect("a schema");
        let inlined = guatiao::schema::inline_refs(&schema).expect("inlined");
        let root = guatiao::schema::SchemaRef::new(&inlined).expect("an object");
        let told = guatiao::schema::differences(root, &config.clone().into(), None, "[secret]")
            .expect("walked");
        let mut keys: Vec<String> = told.iter().map(|d| d.key()).collect();
        keys.sort();
        keys
    }

    /// A configuration that sets nothing differs from the defaults nowhere.
    #[test]
    fn a_configuration_that_sets_nothing_differs_nowhere() {
        assert!(differing(&Map::new()).is_empty());
    }

    #[test]
    fn the_settings_a_configuration_gives_are_listed() {
        let mut config = Map::new();
        config.set("isolation", "inherit");
        assert_eq!(differing(&config), ["isolation"]);
        let mut config = Map::new();
        config.set("home", "python");
        let mut paths = guatiao::List::new();
        paths.push("lib");
        config.set("paths", paths);
        assert_eq!(differing(&config), ["home", "paths"]);
    }
}
