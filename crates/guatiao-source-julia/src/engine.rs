// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Julia as a guatiao-bridge engine: a library is a package, its manifest
//! a `*.guatiao` of type `julia`, its tables built by the Julia binding
//! (`Guatiao.library_of`).

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use guatiao::Map;
use guatiao::library::Note;
use guatiao_bridge::{BridgeError, Config, Engine, Manifest, ManifestFormat, Opened, ThreadModel};

use crate::locate;
use crate::runtime::{self, Opening, Refusal, Wanted};
use crate::settings::JlSettings;

/// A source's view of the one Julia of the process: what it asks Julia
/// to be started with, and what it has to tell its host.
pub(crate) struct Julia {
    wanted: Wanted,
    /// Notes of the libraries this source could not open again.
    notes: Mutex<Vec<Note>>,
}

impl Engine for Julia {
    /// The package's id.
    type Library = String;

    type Settings = JlSettings;

    /// Called from any thread: every request is run on Julia's own.
    const THREADS: ThreadModel = ThreadModel::Any;

    const MANIFESTS: ManifestFormat = ManifestFormat {
        serves: "julia",
        id_key: "package",
        code_extensions: &["jl", "toml"],
        skip_dirs: &["test", "docs", ".git"],
    };

    /// Finds the Julia the configuration names, and refuses one this
    /// process cannot run; starts nothing.
    fn start(config: &Config<JlSettings>) -> Result<Julia, BridgeError> {
        let wanted = wanted(config.engine())?;
        runtime::admits(&wanted).map_err(refusal)?;
        Ok(Julia {
            wanted,
            notes: Mutex::new(Vec::new()),
        })
    }

    /// The package's version, from its `Project.toml` under the
    /// manifest's paths, read through the host.
    fn version_of(&self, manifest: &Manifest) -> Result<String, BridgeError> {
        let name = manifest.id().split('.').next().unwrap_or_default();
        for file in project_files(name, manifest.paths()) {
            let text = manifest.read_file(&file)?;
            let text = String::from_utf8_lossy(&text);
            if top_level(&text, "name").as_deref() != Some(name) {
                continue;
            }
            return top_level(&text, "version").ok_or_else(|| {
                BridgeError::engine(format!("{} states no `version`", file.display()))
            });
        }
        Err(BridgeError::engine(format!(
            "no package `{name}` (a directory holding a Project.toml naming it) under {}",
            manifest.paths().join(", ")
        )))
    }

    /// Loads the package into the one Julia, starting it first.
    fn open(&self, manifest: &Manifest, version: &str) -> Result<Opened<String>, BridgeError> {
        let opening = Opening {
            id: manifest.id(),
            version,
            stamp: manifest.stamp(),
            paths: manifest.paths(),
        };
        match runtime::open(&self.wanted, &opening) {
            Ok(address) => Ok(Opened::Built {
                library: manifest.id().to_string(),
                descriptor: crate::exports::descriptor(address)?,
            }),
            Err(Refusal::Reload(why)) => {
                let mut detail = Map::new();
                detail.set("id", manifest.id());
                detail.set("version", version);
                let note = Note::new(manifest.id(), why.clone()).with_detail(detail);
                let mut notes = self.notes.lock().unwrap_or_else(PoisonError::into_inner);
                if !notes.contains(&note) {
                    notes.push(note);
                }
                Err(BridgeError::Engine(why))
            }
            Err(other) => Err(refusal(other)),
        }
    }

    fn close(&self, library: String) {
        runtime::close(&library);
    }

    /// Why Julia did not start, and each library whose new version needs
    /// a new process.
    fn notes(&self) -> Vec<Note> {
        let mut notes = Vec::new();
        if let Some(why) = runtime::failure() {
            notes.push(Note::new("julia", why));
        }
        notes.extend(
            self.notes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .iter()
                .cloned(),
        );
        notes
    }
}

fn refusal(refusal: Refusal) -> BridgeError {
    match refusal {
        Refusal::Unavailable(why) => BridgeError::Unavailable(why),
        Refusal::Conflict(key, why) => BridgeError::config(key, why),
        Refusal::Engine(why) | Refusal::Reload(why) => BridgeError::Engine(why),
    }
}

/// What the settings ask Julia to be started with. A relative `julia` is
/// this file's directory's; `project`, `load_path` and `library` are made
/// absolute against the current directory, as `dirs` are.
fn wanted(settings: &JlSettings) -> Result<Wanted, BridgeError> {
    let julia = match (&settings.julia, std::env::var_os("JULIA_BINDIR")) {
        (Some(named), _) => {
            let beside = crate::julia::own_path()
                .and_then(|own| Path::new(&own).parent().map(Path::to_path_buf));
            let path = match &beside {
                Some(beside) if Path::new(named).is_relative() => beside.join(named),
                _ => PathBuf::from(named),
            };
            Some(locate::named(&path).map_err(|why| BridgeError::config("julia", why))?)
        }
        (None, Some(bindir)) if !bindir.is_empty() => Some(
            locate::from_bindir(Path::new(&bindir))
                .map_err(|why| BridgeError::Unavailable(format!("JULIA_BINDIR: {why}")))?,
        ),
        (None, _) => None,
    };
    let absolute = |text: &str| -> String {
        std::path::absolute(text).map_or_else(|_| text.to_string(), |p| p.display().to_string())
    };
    let library = match &settings.library {
        Some(library) => absolute(library),
        None if std::env::var_os("GUATIAO_LIBRARY").is_some_and(|v| !v.is_empty()) => String::new(),
        None => crate::julia::own_path().unwrap_or_default(),
    };
    Ok(Wanted {
        julia,
        project: settings
            .project
            .as_deref()
            .map(absolute)
            .unwrap_or_default(),
        library,
        load_path: settings.load_path.iter().map(|p| absolute(p)).collect(),
    })
}

/// The project files that may be the package `name`'s under `paths`: in a
/// directory of that name (or `name.jl`), or a path that is the package.
fn project_files(name: &str, paths: &[String]) -> Vec<PathBuf> {
    paths
        .iter()
        .flat_map(|path| {
            let path = Path::new(path);
            [
                path.join(name),
                path.join(format!("{name}.jl")),
                path.to_path_buf(),
            ]
        })
        .flat_map(|dir| [dir.join("JuliaProject.toml"), dir.join("Project.toml")])
        .filter(|file| file.is_file())
        .collect()
}

/// A text value of `key` before the first table of a TOML file, as Pkg
/// writes `Project.toml`.
fn top_level(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            return None;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        if k.trim() != key {
            continue;
        }
        let v = v.trim();
        let quoted = v
            .strip_prefix('"')
            .and_then(|v| v.split_once('"'))
            .map(|(inner, _)| inner.to_string());
        return quoted;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_file_states_its_name_and_version() {
        let text = "name = \"JlGreeter\"\nuuid = \"fd48\"\nversion = \"1.0.0\" # a comment\n\n[deps]\nversion = \"9\"\n";
        assert_eq!(top_level(text, "name").as_deref(), Some("JlGreeter"));
        assert_eq!(top_level(text, "version").as_deref(), Some("1.0.0"));
        assert_eq!(top_level("[deps]\nversion = \"1\"\n", "version"), None);
    }

    #[test]
    fn the_example_package_is_found_under_its_manifest_paths() {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/julia_provider");
        let paths = [examples.display().to_string()];
        let found = project_files("JlGreeter", &paths);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0]
                .parent()
                .is_some_and(|dir| dir.ends_with("JlGreeter"))
        );
        assert!(project_files("NoSuchPackage", &paths).is_empty());
    }
}
