// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The one Julia of the process, shared by every source this file starts,
//! and what it loaded.
//!
//! Julia starts at the first library opened and never stops. A module is
//! loaded once per process: a package whose files changed after it was
//! loaded is not loaded again, and its new version needs a new process.

#![forbid(unsafe_code)]

use alloc::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::julia::{self, Boot, Job};
use crate::locate::{self, Install};

/// What a source asks Julia to be started with.
#[derive(Clone, Debug)]
pub(crate) struct Wanted {
    /// The installation, when the configuration or `JULIA_BINDIR` names
    /// one; else the `julia` on `PATH` is asked when Julia starts, and a
    /// Julia already running is taken.
    pub(crate) julia: Option<Install>,
    /// The project made active, or empty.
    pub(crate) project: String,
    /// The guatiao library the binding calls, or empty for its own search.
    pub(crate) library: String,
    /// Directories put on `LOAD_PATH`.
    pub(crate) load_path: Vec<String>,
}

/// Why Julia did not serve.
#[derive(Debug)]
pub(crate) enum Refusal {
    /// Julia cannot run here, or did not start.
    Unavailable(String),
    /// Julia runs under other settings: the key, and why.
    Conflict(&'static str, String),
    /// Julia's own words: a package that does not load.
    Engine(String),
    /// A package loaded earlier cannot be loaded as it is now.
    Reload(String),
}

/// A package this process loaded.
struct Loaded {
    /// The stamp of the manifest it was loaded under.
    stamp: String,
    version: String,
    /// The package's directory, or empty.
    dir: String,
    /// Its descriptor's address.
    address: usize,
    /// Sources serving it now.
    holders: usize,
    /// Its library was closed: opened again, Julia builds another from the
    /// module it keeps.
    closed: bool,
}

struct Running {
    install: Install,
    project: String,
    library: String,
    jobs: Sender<Job>,
    loaded: BTreeMap<String, Loaded>,
}

enum State {
    Idle,
    Running(Running),
    /// Julia did not start, in these words: what it left cannot start again.
    Failed(String),
}

static STATE: Mutex<State> = Mutex::new(State::Idle);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

const ELSEWHERE: &str = "this process already runs a Julia this file did not start (the host is \
    Julia, or another copy of this file started it), and one Julia runs per process: a Julia \
    host registers its packages itself, with `Guatiao.register_library`";

/// Whether a source asking for `wanted` can be served in this process,
/// asked when it is added: refused when Julia runs under other settings,
/// did not start, or runs and this file did not start it.
pub(crate) fn admits(wanted: &Wanted) -> Result<(), Refusal> {
    match &*state() {
        State::Running(running) => conflict(running, wanted),
        State::Failed(why) => Err(failed(why)),
        State::Idle if julia::running_elsewhere() => {
            Err(Refusal::Unavailable(ELSEWHERE.to_string()))
        }
        State::Idle => Ok(()),
    }
}

fn failed(why: &str) -> Refusal {
    Refusal::Unavailable(format!(
        "Julia did not start earlier in this process: {why}"
    ))
}

fn conflict(running: &Running, wanted: &Wanted) -> Result<(), Refusal> {
    if let Some(install) = &wanted.julia
        && install.library != running.install.library
    {
        return Err(Refusal::Conflict(
            "julia",
            format!(
                "asks for the Julia at {}, and this process already runs the one at {}: one \
                 Julia runs per process",
                install.library.display(),
                running.install.library.display()
            ),
        ));
    }
    if wanted.project != running.project {
        return Err(Refusal::Conflict(
            "project",
            format!(
                "asks for the project {}, and this process's one Julia already runs with {}",
                shown(&wanted.project),
                shown(&running.project)
            ),
        ));
    }
    if wanted.library != running.library {
        return Err(Refusal::Conflict(
            "library",
            format!(
                "asks the Julia binding to call {}, and this process's one Julia already calls {}",
                shown(&wanted.library),
                shown(&running.library)
            ),
        ));
    }
    Ok(())
}

fn shown(setting: &str) -> String {
    if setting.is_empty() {
        "none".to_string()
    } else {
        setting.to_string()
    }
}

/// Starts Julia for `wanted`, when nothing runs: the caller holds the state.
fn boot(state: &mut State, wanted: &Wanted) -> Result<(), Refusal> {
    match state {
        State::Running(running) => return conflict(running, wanted),
        State::Failed(why) => return Err(failed(why)),
        State::Idle => {}
    }
    if julia::running_elsewhere() {
        return Err(Refusal::Unavailable(ELSEWHERE.to_string()));
    }
    let install = match &wanted.julia {
        Some(install) => install.clone(),
        None => locate::on_path().map_err(|why| {
            Refusal::Unavailable(format!(
                "no Julia found: name one with the setting `julia` or `JULIA_BINDIR`, or put \
                 `julia` on PATH ({why})"
            ))
        })?,
    };
    let mut fields = vec![wanted.project.clone(), wanted.library.clone()];
    fields.extend(wanted.load_path.iter().cloned());
    let booted = julia::start(Boot {
        library: install.library.clone(),
        bindir: install.bindir.clone(),
        fields,
    });
    match booted {
        Ok(jobs) => {
            *state = State::Running(Running {
                install,
                project: wanted.project.clone(),
                library: wanted.library.clone(),
                jobs,
                loaded: BTreeMap::new(),
            });
            Ok(())
        }
        Err(why) => {
            let why = format!(
                "the Julia at {} did not start: {why}",
                install.library.display()
            );
            *state = State::Failed(why.clone());
            Err(Refusal::Unavailable(why))
        }
    }
}

/// Runs `job` on Julia's thread and waits for its answer.
fn run<T: Send + 'static>(
    jobs: &Sender<Job>,
    job: impl FnOnce(&julia::Julia) -> T + Send + 'static,
) -> Result<T, Refusal> {
    let (reply, answer) = std::sync::mpsc::channel();
    jobs.send(Box::new(move |julia| {
        let _ = reply.send(job(julia));
    }))
    .map_err(|_| Refusal::Unavailable("Julia's thread is gone".to_string()))?;
    answer
        .recv()
        .map_err(|_| Refusal::Unavailable("Julia's thread stopped during the request".to_string()))
}

/// What a library asks to be opened as.
pub(crate) struct Opening<'a> {
    pub(crate) id: &'a str,
    pub(crate) version: &'a str,
    pub(crate) stamp: &'a str,
    /// The manifest's paths: package directories put on `LOAD_PATH`, and
    /// where the package must be found.
    pub(crate) paths: &'a [String],
}

/// Held for a whole [`open`] or [`close`], so that each sees what the one
/// before it left in Julia.
static TURN: Mutex<()> = Mutex::new(());

/// Opens the package `opening` names in the one Julia, starting it for
/// `wanted` first: the address of the descriptor the Julia binding built.
pub(crate) fn open(wanted: &Wanted, opening: &Opening<'_>) -> Result<usize, Refusal> {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let jobs = {
        let mut state = state();
        boot(&mut state, wanted)?;
        let State::Running(running) = &mut *state else {
            unreachable!("Julia runs once booted");
        };
        if let Some(loaded) = running.loaded.get_mut(opening.id) {
            loaded.serves(opening)?;
            if !loaded.closed {
                loaded.holders += 1;
                return Ok(loaded.address);
            }
        }
        running.jobs.clone()
    };
    let mut fields = vec![opening.id.to_string(), opening.version.to_string()];
    fields.extend(wanted.load_path.iter().cloned());
    fields.extend(opening.paths.iter().cloned());
    let answer = run(&jobs, move |julia| {
        let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
        julia.open(&fields)
    })?
    .map_err(Refusal::Engine)?;
    let mut lines = answer.lines();
    let address: usize = lines
        .next()
        .and_then(|a| a.parse().ok())
        .ok_or_else(|| Refusal::Engine(format!("Julia answered no descriptor: {answer}")))?;
    let mut loaded = Loaded {
        stamp: opening.stamp.to_string(),
        version: lines.next().unwrap_or_default().to_string(),
        dir: lines.next().unwrap_or_default().to_string(),
        address,
        holders: 0,
        closed: false,
    };
    let served = loaded.serves(opening);
    loaded.holders = usize::from(served.is_ok());
    if let State::Running(running) = &mut *state() {
        running.loaded.insert(opening.id.to_string(), loaded);
    }
    served.map(|()| address)
}

impl Loaded {
    /// Whether what was loaded is what `opening` asks for: the package its
    /// manifest names, its files as they were.
    fn serves(&self, opening: &Opening<'_>) -> Result<(), Refusal> {
        if !self.dir.is_empty() && !within(Path::new(&self.dir), opening.paths) {
            return Err(Refusal::Engine(format!(
                "`{}` was loaded from {}, outside the paths its manifest names ({})",
                opening.id,
                self.dir,
                opening.paths.join(", ")
            )));
        }
        if self.stamp != opening.stamp || self.version != opening.version {
            return Err(Refusal::Reload(format!(
                "`{}` changed after this process loaded it at {}, and Julia loads a module once: \
                 this process keeps the version it loaded, and {} needs a new process",
                opening.id, self.version, opening.version
            )));
        }
        Ok(())
    }
}

fn within(dir: &Path, paths: &[String]) -> bool {
    let canonical = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let dir = canonical(dir);
    paths
        .iter()
        .any(|path| dir.starts_with(canonical(&PathBuf::from(path))))
}

/// A source let go of the package `id`: the last one closes its library,
/// which lets each provider's one instance go.
pub(crate) fn close(id: &str) {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let jobs = {
        let mut state = state();
        let State::Running(running) = &mut *state else {
            return;
        };
        let Some(loaded) = running.loaded.get_mut(id) else {
            return;
        };
        loaded.holders = loaded.holders.saturating_sub(1);
        if loaded.holders > 0 || loaded.closed {
            return;
        }
        loaded.closed = true;
        running.jobs.clone()
    };
    let id = id.to_string();
    let _ = run(&jobs, move |julia| julia.close(&id));
}

/// Why Julia did not start, when it did not.
pub(crate) fn failure() -> Option<String> {
    match &*state() {
        State::Failed(why) => Some(why.clone()),
        _ => None,
    }
}
