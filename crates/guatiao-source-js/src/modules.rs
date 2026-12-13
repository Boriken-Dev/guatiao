// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which modules a library can import: the four it is given
//! (`guatiao`, `guatiao/kinds`, `guatiao/provide`, `guatiao/host`) and the files under
//! its own paths, by relative specifier.

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use core::cell::{Cell, RefCell};
use std::path::{Component, Path, PathBuf};

use guatiao_bridge::Manifest;
use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::module::Declared;
use rquickjs::{Ctx, Error, Module, Result};

/// The modules a library is given, by the name it imports them as.
const BUILTIN: [(&str, &str); 4] = [
    ("guatiao", include_str!("prelude/guatiao.js")),
    ("guatiao/kinds", include_str!("prelude/kinds.js")),
    ("guatiao/provide", include_str!("prelude/provide.js")),
    ("guatiao/host", include_str!("prelude/host.js")),
];

/// What one open context may import: the paths its files may come from,
/// and the manifest they are read through.
type Allowed = (Vec<PathBuf>, Manifest);

/// What each open context may import, by context.
#[derive(Clone, Default)]
pub(crate) struct Roots(Rc<RefCell<BTreeMap<usize, Allowed>>>);

impl Roots {
    fn key(ctx: &Ctx<'_>) -> usize {
        ctx.as_raw().as_ptr() as usize
    }

    /// Lets `ctx` import files under `paths`, as the files themselves are
    /// found (a link out of them does not lead out), each read through
    /// `manifest`'s host.
    pub(crate) fn allow(&self, ctx: &Ctx<'_>, paths: Vec<PathBuf>, manifest: Manifest) {
        let real = paths
            .into_iter()
            .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
            .collect();
        self.0.borrow_mut().insert(Self::key(ctx), (real, manifest));
    }

    /// A module file `ctx`'s library imports, read through its manifest's
    /// host: the bytes the host's check was shown are the module run.
    fn read(&self, ctx: &Ctx<'_>, file: &Path) -> core::result::Result<Vec<u8>, String> {
        let manifest = self
            .0
            .borrow()
            .get(&Self::key(ctx))
            .map(|(_, manifest)| manifest.clone())
            .ok_or_else(|| "no library is open in this context".to_string())?;
        // The loader's own words name the module already.
        manifest
            .read_file(file)
            .map(|bytes| bytes.to_vec())
            .map_err(|e| match e {
                guatiao_bridge::BridgeError::Refused { why, .. } => {
                    format!("refused by the host's check: {why}")
                }
                other => other.to_string(),
            })
    }

    /// Takes the permission back.
    pub(crate) fn forget(&self, ctx: &Ctx<'_>) {
        self.0.borrow_mut().remove(&Self::key(ctx));
    }

    /// The file as the files themselves are found (links followed), if it
    /// is under the paths `ctx` may import from. It is that path that is
    /// loaded: what was checked is what is read, and one file is one module
    /// whatever it was imported as.
    fn allows(&self, ctx: &Ctx<'_>, file: &Path) -> Option<PathBuf> {
        let real = std::fs::canonicalize(file).ok()?;
        self.0
            .borrow()
            .get(&Self::key(ctx))
            .is_some_and(|(paths, _)| paths.iter().any(|p| real.starts_with(p)))
            .then_some(real)
    }
}

/// `path` with `.` and `..` resolved by name alone: symbolic links are not
/// followed.
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else if !out.has_root() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Resolves what a module imports, to the file's absolute path or a
/// built-in's name.
pub(crate) struct Resolve {
    pub(crate) roots: Roots,
    /// Whether the call running was stopped: an `import()` it left queued
    /// then reaches no file.
    pub(crate) stopped: Rc<Cell<bool>>,
}

/// What an import made while the call is stopped is refused with.
const STOPPED: &str = "the call was stopped";

impl Resolver for Resolve {
    fn resolve<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> Result<String> {
        if self.stopped.get() {
            return Err(Error::new_resolving_message(base, name, STOPPED));
        }
        if BUILTIN.iter().any(|(n, _)| *n == name) {
            return Ok(name.to_string());
        }
        let relative = name.starts_with("./") || name.starts_with("../");
        if !relative && !Path::new(name).is_absolute() {
            return Err(Error::new_resolving_message(
                base,
                name,
                "a library imports guatiao, guatiao/kinds, guatiao/provide, guatiao/host and files by relative path",
            ));
        }
        let joined = if relative {
            Path::new(base)
                .parent()
                .map_or_else(|| PathBuf::from(name), |dir| dir.join(name))
        } else {
            PathBuf::from(name)
        };
        let file = normalize(&joined);
        match self.roots.allows(ctx, &file) {
            Some(real) => Ok(real.display().to_string()),
            None => Err(Error::new_resolving_message(
                base,
                name,
                "outside the paths of the library, or not there",
            )),
        }
    }
}

/// Loads a built-in's source or a module file's.
pub(crate) struct Load {
    /// What each context may import, and what its files are read through.
    pub(crate) roots: Roots,
    /// As [`Resolve::stopped`].
    pub(crate) stopped: Rc<Cell<bool>>,
}

impl Loader for Load {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        attributes: Option<ImportAttributes<'js>>,
    ) -> Result<Module<'js, Declared>> {
        if self.stopped.get() {
            return Err(Error::new_loading_message(name, STOPPED));
        }
        if let Some((_, source)) = BUILTIN.iter().find(|(n, _)| *n == name) {
            return Module::declare(ctx.clone(), name, *source);
        }
        if attributes.is_some_and(|a| a.keys().next().is_some()) {
            return Err(Error::new_loading_message(
                name,
                "import attributes (JSON modules) are not served",
            ));
        }
        let source = self
            .roots
            .read(ctx, Path::new(name))
            .map_err(|why| Error::new_loading_message(name, why))?;
        Module::declare(ctx.clone(), name, source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_are_resolved_by_name() {
        assert_eq!(
            normalize(Path::new("/a/b/../c/./d.js")),
            PathBuf::from("/a/c/d.js")
        );
        assert_eq!(normalize(Path::new("/a/../../b")), PathBuf::from("/b"));
    }
}
