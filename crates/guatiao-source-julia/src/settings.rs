// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The settings this source declares: what a host reads before the file
//! is mapped, and checks a configuration against.

use guatiao::{FromValue, Schema};

/// What this source reads beside the settings every bridge shares. Julia
/// runs once per process: the first library opened starts it under
/// `julia`, `project` and `library`, and a source asking for others is
/// refused.
#[derive(Clone, Debug, Default, Schema, FromValue)]
pub(crate) struct JlSettings {
    /// The Julia installation to run: its directory, its `bin` or `lib`
    /// directory, or libjulia itself, relative to this file's directory.
    /// Else `JULIA_BINDIR`, else the `julia` on `PATH` is asked for its
    /// `Sys.BINDIR`. Julia runs code from this installation.
    pub(crate) julia: Option<String>,
    /// A Julia project (a directory holding `Project.toml`, or the file)
    /// made active before any package loads, as `julia --project` does:
    /// packages its manifest names are found first. Julia loads and runs
    /// packages from it.
    pub(crate) project: Option<String>,
    /// Put on Julia's `LOAD_PATH` when a library opens: where `Guatiao` and
    /// shared kind packages are. Julia loads and runs packages from these
    /// directories.
    #[map(default)]
    pub(crate) load_path: Vec<String>,
    /// The guatiao library the Julia binding calls (`Guatiao.use_library`):
    /// a file exporting the core's C functions, or a directory holding
    /// guatiao's own. Else `GUATIAO_LIBRARY`, else this file, which exports
    /// them.
    pub(crate) library: Option<String>,
}

#[cfg(test)]
mod tests {
    use guatiao::Map;
    use guatiao_bridge::BridgeSettings;

    use super::*;

    fn differing(config: &Map) -> Vec<String> {
        let schema = BridgeSettings::<JlSettings>::schema().expect("a schema");
        let inlined = guatiao::schema::inline_refs(&schema).expect("inlined");
        let root = guatiao::schema::SchemaRef::new(&inlined).expect("an object");
        let told = guatiao::schema::differences(root, &config.clone().into(), None, "[secret]")
            .expect("walked");
        let mut keys: Vec<String> = told.iter().map(|d| d.key()).collect();
        keys.sort();
        keys
    }

    #[test]
    fn a_configuration_that_sets_nothing_differs_nowhere() {
        assert!(differing(&Map::new()).is_empty());
    }

    #[test]
    fn the_settings_a_configuration_gives_are_listed() {
        let mut config = Map::new();
        config.set("julia", "julia-1.10");
        let mut paths = guatiao::List::new();
        paths.push("packages");
        config.set("load_path", paths);
        assert_eq!(differing(&config), ["julia", "load_path"]);
    }

    #[test]
    fn a_configuration_is_read_with_its_defaults() {
        let mut config = Map::new();
        config.set("project", "env");
        let read = BridgeSettings::<JlSettings>::from_map(&config).expect("read");
        let own = &read.engine;
        assert_eq!(own.project.as_deref(), Some("env"));
        assert!(own.julia.is_none() && own.library.is_none() && own.load_path.is_empty());
    }
}
