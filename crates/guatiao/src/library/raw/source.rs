// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A source's table, read where it enters and called; a source file
//! opened; and what a library a source served answers when the registry
//! closes it.

use alloc::sync::Arc;

use super::check::{Bounds, Refusal};
use super::*;
use crate::library::desc::SourceInfo;
use crate::library::kind::ProviderError;
use crate::library::source::{Candidate, Note, Source};
use crate::value::types::List;

/// The slots of a source table, read out and checked.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Table {
    ctx: *mut c_void,
    list: unsafe extern "C" fn(
        *mut c_void,
        *const HostInfo<'static>,
        *mut List,
        *mut ProviderError,
    ) -> Status,
    open: unsafe extern "C" fn(
        *mut c_void,
        *const HostInfo<'static>,
        Str,
        *mut *const LibraryInfo<'static>,
        *mut ProviderError,
    ) -> Status,
    close: Option<unsafe extern "C" fn(*mut c_void, Str, *const LibraryInfo<'static>)>,
    notes: Option<unsafe extern "C" fn(*mut c_void, *mut List, *mut ProviderError) -> Status>,
}

/// One source a registry holds: a source a Rust host linked, or a table
/// it read.
pub(crate) enum SourceImpl {
    Rust(Box<dyn Source>),
    Table(Table),
}

/// A source, named, and shared by the registry and every library it
/// served while one is open.
pub(crate) struct SourceCell {
    pub(crate) name: String,
    imp: SourceImpl,
    /// The file it came from, kept mapped: never closed, since a library it
    /// served may outlive the registry.
    #[cfg(feature = "loader")]
    _mapping: Option<core::mem::ManuallyDrop<libloading::Library>>,
    /// What keeps a verified source file as it was checked while it is
    /// mapped; empty for one added unchecked.
    #[cfg(feature = "loader")]
    _hold: super::verify::Hold,
}

impl core::fmt::Debug for SourceCell {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SourceCell")
            .field("name", &self.name)
            .finish()
    }
}

// SAFETY: a source's slots are the source's contract to call from any
// thread, one at a time per source, which the registry holding it by
// `&mut` gives; its `ctx` is only passed back to them.
unsafe impl Send for SourceCell {}
// SAFETY: as above; a shared `SourceCell` only reads its fields.
unsafe impl Sync for SourceCell {}

/// What opening one candidate came to.
pub(crate) enum Opening {
    /// The registry's answer for any library: loaded, declined, rejected.
    Opened(Opened),
    /// The source refused, in its own words.
    Refused(String),
}

/// The library a source served: what closing it tells the source.
#[derive(Debug)]
pub(crate) struct Served {
    source: Arc<SourceCell>,
    pub(crate) id: String,
    pub(crate) stamp: String,
    /// The descriptor a table's `open` answered, by address.
    info: usize,
    pub(crate) parts: Option<Box<crate::library::kind::LibraryParts>>,
}

impl Served {
    /// Tells the source its library is closed.
    pub(crate) fn close(self) {
        self.source.close(&self.id, &self.stamp, self.info);
    }
}

impl SourceCell {
    /// A source a Rust host links.
    pub(crate) fn rust(name: &str, source: Box<dyn Source>) -> Arc<SourceCell> {
        Arc::new(SourceCell {
            name: name.to_string(),
            imp: SourceImpl::Rust(source),
            #[cfg(feature = "loader")]
            _mapping: None,
            #[cfg(feature = "loader")]
            _hold: super::verify::Hold::default(),
        })
    }

    /// A table a host links, read under the checks every descriptor gets.
    pub(crate) fn table(name: &str, raw: *const SourceInfo) -> Result<Arc<SourceCell>, Rejected> {
        // SAFETY: handing over a table is the host's trust in its producer,
        // as registering an entry point is; what can be checked is.
        let table = unsafe { read_source(raw, Bounds::ANY) }?;
        Ok(Arc::new(SourceCell {
            name: name.to_string(),
            imp: SourceImpl::Table(table),
            #[cfg(feature = "loader")]
            _mapping: None,
            #[cfg(feature = "loader")]
            _hold: super::verify::Hold::default(),
        }))
    }

    /// Every candidate the source lists, and a sentence for each entry of
    /// its list that is not one.
    pub(crate) fn list(&self, host: Host) -> Result<(Vec<Candidate>, Vec<String>), String> {
        let list = match &self.imp {
            SourceImpl::Rust(source) => {
                return match catch_unwind(AssertUnwindSafe(|| source.list(host))) {
                    Ok(Ok(found)) => Ok((found, Vec::new())),
                    Ok(Err(e)) => Err(e.message().to_string()),
                    Err(payload) => {
                        core::mem::forget(payload);
                        Err("the source panicked while listing".to_string())
                    }
                };
            }
            SourceImpl::Table(table) => {
                let mut out = <List as crate::library::kind::Carrier>::carrier(Alloc::rust());
                let mut err = ProviderError::none();
                let status = crate::exports::guard_with(Status::GUATIAO_ERR_INTERNAL, || {
                    // SAFETY: the slot the table declared, called as its
                    // contract says: its `ctx`, the host block, an out slot
                    // holding a carrier and one for its words.
                    unsafe { (table.list)(table.ctx, host.as_raw(), &mut out, &mut err) }
                });
                if status != Status::GUATIAO_OK {
                    // A list it answered while refusing is still a list it
                    // handed over: freed here, through the allocators it records.
                    drop(out);
                    return Err(refusal(
                        "the source could not list its libraries",
                        status,
                        err,
                    ));
                }
                drop(err);
                out
            }
        };
        Ok(read_candidates(&list))
    }

    /// What the source wants its host to see now, with a sentence for each
    /// entry of its answer that is not a note; or why it gave no answer.
    pub(crate) fn notes(&self) -> Result<(Vec<Note>, Vec<String>), String> {
        let list = match &self.imp {
            SourceImpl::Rust(source) => {
                return match catch_unwind(AssertUnwindSafe(|| source.notes())) {
                    Ok(Ok(notes)) => Ok((notes, Vec::new())),
                    Ok(Err(e)) => Err(format!(
                        "the source could not tell its notes: {}",
                        e.message()
                    )),
                    Err(payload) => {
                        core::mem::forget(payload);
                        Err("the source panicked while telling its notes".to_string())
                    }
                };
            }
            SourceImpl::Table(table) => {
                let Some(notes) = table.notes else {
                    return Ok((Vec::new(), Vec::new()));
                };
                let mut out = <List as crate::library::kind::Carrier>::carrier(Alloc::rust());
                let mut err = ProviderError::none();
                let status = crate::exports::guard_with(Status::GUATIAO_ERR_INTERNAL, || {
                    // SAFETY: the slot the table declared, called as its
                    // contract says: its `ctx`, an out slot holding a
                    // carrier and one for its words.
                    unsafe { notes(table.ctx, &mut out, &mut err) }
                });
                if status != Status::GUATIAO_OK {
                    drop(out);
                    return Err(refusal("the source could not tell its notes", status, err));
                }
                drop(err);
                out
            }
        };
        Ok(read_notes(&list))
    }

    /// Opens the candidate `id`, listed under `stamp`.
    pub(crate) fn open(self: &Arc<Self>, host: Host, id: &str, stamp: &str) -> Opening {
        let served = |info: usize, parts| {
            Origin::Served(Served {
                source: Arc::clone(self),
                id: id.to_string(),
                stamp: stamp.to_string(),
                info,
                parts,
            })
        };
        match &self.imp {
            SourceImpl::Rust(source) => {
                let local = match catch_unwind(AssertUnwindSafe(|| source.open(host, id))) {
                    Ok(Ok(local)) => local,
                    Ok(Err(e)) => return Opening::Refused(e.message().to_string()),
                    Err(payload) => {
                        core::mem::forget(payload);
                        return Opening::Refused("the source panicked while opening".to_string());
                    }
                };
                match open_local(Some(local)) {
                    Opened::Loaded(view, mut origin) => {
                        let parts = origin.take_parts();
                        Opening::Opened(Opened::Loaded(view, served(0, parts)))
                    }
                    other => {
                        // Opened and not kept: the source hears of it at once.
                        self.close(id, stamp, 0);
                        Opening::Opened(other)
                    }
                }
            }
            SourceImpl::Table(table) => {
                let mut out: *const LibraryInfo<'static> = core::ptr::null();
                let mut err = ProviderError::none();
                let status = crate::exports::guard_with(Status::GUATIAO_ERR_INTERNAL, || {
                    // SAFETY: the slot the table declared, called as its
                    // contract says, with writable out slots.
                    unsafe {
                        (table.open)(table.ctx, host.as_raw(), Str::new(id), &mut out, &mut err)
                    }
                });
                if status != Status::GUATIAO_OK {
                    let e = crate::library::kind::take_err(err, status);
                    let words = e.message();
                    return Opening::Refused(if words.is_empty() {
                        format!("the source refused to open it ({status:?})")
                    } else {
                        words.to_string()
                    });
                }
                drop(err);
                if out.is_null() {
                    return Opening::Opened(Opened::Declined);
                }
                // SAFETY: non-null, from the source's `open`, and valid until
                // its `close`; a source serves descriptors from wherever it
                // builds them, so no image bounds them.
                match unsafe { read_library(out, Bounds::ANY) } {
                    Ok(view) => Opening::Opened(Opened::Loaded(view, served(out as usize, None))),
                    Err(why) => {
                        self.close(id, stamp, out as usize);
                        Opening::Opened(Opened::Rejected(why))
                    }
                }
            }
        }
    }

    /// Tells the source one open of `id` is closed. A panic stops here.
    fn close(&self, id: &str, stamp: &str, info: usize) {
        match &self.imp {
            SourceImpl::Rust(source) => {
                if let Err(payload) = catch_unwind(AssertUnwindSafe(|| source.close(id, stamp))) {
                    core::mem::forget(payload);
                }
            }
            SourceImpl::Table(table) => {
                if let Some(close) = table.close {
                    crate::exports::guard_with((), || {
                        // SAFETY: the slot the table declared, with the
                        // descriptor its own `open` answered for `id`.
                        unsafe {
                            close(table.ctx, Str::new(id), info as *const LibraryInfo<'static>)
                        }
                    });
                }
            }
        }
    }
}

/// `what` a source failed to do, with the words it wrote in `err`, if any.
fn refusal(what: &str, status: Status, err: ProviderError) -> String {
    let e = crate::library::kind::take_err(err, status);
    match e.message() {
        "" => format!("{what} ({status:?})"),
        words => format!("{what} ({status:?}): {words}"),
    }
}

/// The candidates in a list a source answered: a map each, with text
/// `id`, `version` and `stamp` and a list of text `kinds`. An entry that is
/// not one is a sentence in the second list, and the rest still count.
fn read_candidates(list: &List) -> (Vec<Candidate>, Vec<String>) {
    use crate::value::convert::TryAsRef;
    let mut found = Vec::new();
    let mut wrong = Vec::new();
    for (at, entry) in list.iter().enumerate() {
        let Some(map) = TryAsRef::<Map>::try_as_ref(entry) else {
            wrong.push(format!("entry {at} of the source's list is not a map"));
            continue;
        };
        let text = |key: &str| map.get(key).and_then(|v| TryAsRef::<str>::try_as_ref(v));
        let Some(id) = text("id").filter(|id| !id.is_empty()) else {
            wrong.push(format!("entry {at} of the source's list has no text `id`"));
            continue;
        };
        let kinds = map
            .get("kinds")
            .and_then(|v| TryAsRef::<List>::try_as_ref(v))
            .map(|l| {
                l.iter()
                    .filter_map(|k| TryAsRef::<str>::try_as_ref(k).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        found.push(Candidate::new(
            id,
            text("version").unwrap_or_default(),
            kinds,
            text("stamp").unwrap_or_default(),
        ));
    }
    (found, wrong)
}

/// The notes in a list a source answered: a map each, with text `text`,
/// and optionally text `subject` and a map `detail`. An entry that is not
/// one is a sentence in the second list, and the rest still count.
fn read_notes(list: &List) -> (Vec<Note>, Vec<String>) {
    use crate::value::convert::TryAsRef;
    let mut found = Vec::new();
    let mut wrong = Vec::new();
    for (at, entry) in list.iter().enumerate() {
        let Some(map) = TryAsRef::<Map>::try_as_ref(entry) else {
            wrong.push(format!("note {at} of the source's notes is not a map"));
            continue;
        };
        let Some(text) = map
            .get("text")
            .and_then(|v| TryAsRef::<str>::try_as_ref(v))
            .filter(|t| !t.is_empty())
        else {
            wrong.push(format!(
                "note {at} of the source's notes has no text `text`"
            ));
            continue;
        };
        let subject = match map.get("subject") {
            None => "",
            Some(v) => match TryAsRef::<str>::try_as_ref(v) {
                Some(subject) => subject,
                None => {
                    wrong.push(format!(
                        "note {at} of the source's notes has a `subject` that is not text"
                    ));
                    continue;
                }
            },
        };
        let detail = match map.get("detail") {
            None => Map::new(),
            Some(v) => match TryAsRef::<Map>::try_as_ref(v) {
                // Copied into this binary's allocator: the source's answer is
                // freed once read.
                Some(detail) => Map::clone(detail),
                None => {
                    wrong.push(format!(
                        "note {at} of the source's notes has a `detail` that is not a map"
                    ));
                    continue;
                }
            },
        };
        found.push(Note::new(subject, text).with_detail(detail));
    }
    (found, wrong)
}

/// Reads a source table under the checks every descriptor gets and, for
/// a mapped source, its image's bounds for the slots.
///
/// # Safety
///
/// `raw` came from a source's entry point or a host's registration, and
/// its producer's contract is that it is valid while it is read.
unsafe fn read_source(raw: *const SourceInfo, bounds: Bounds) -> Result<Table, Rejected> {
    const WHAT: &str = "the source table";
    if raw.is_null() {
        return Err(Refusal::new(WHAT, "is null").into());
    }
    // The table itself may live anywhere the source built it; its slots
    // are what an image bounds.
    Bounds::ANY
        .data(raw as usize, size_of::<u32>(), align_of::<SourceInfo>())
        .map_err(|why| Refusal::new(WHAT, why))?;
    // SAFETY: the leading word passed the checks.
    let declared = unsafe { core::ptr::addr_of!((*raw).struct_size).read() } as usize;
    if declared < SourceInfo::floor() {
        return Err(Refusal::short(WHAT, declared, SourceInfo::floor()).into());
    }
    Bounds::ANY
        .data(raw as usize, declared, align_of::<SourceInfo>())
        .map_err(|why| Refusal::new(WHAT, why))?;
    // SAFETY: every field read below lies within the floor, now readable.
    let info = unsafe { raw.read() };
    if info.abi_version != crate::library::desc::ABI_VERSION {
        return Err(Rejected::UnsupportedAbi {
            declared: info.abi_version,
        });
    }
    let code =
        |addr: usize, what: &'static str| bounds.code(addr).map_err(|why| Refusal::new(what, why));
    let Some(list) = info.list else {
        return Err(Refusal::new("the source's `list` slot", "is null").into());
    };
    let Some(open) = info.open else {
        return Err(Refusal::new("the source's `open` slot", "is null").into());
    };
    code(list as usize, "the source's `list` slot")?;
    code(open as usize, "the source's `open` slot")?;
    if let Some(close) = info.close {
        code(close as usize, "the source's `close` slot")?;
    }
    if let Some(notes) = info.notes {
        code(notes as usize, "the source's `notes` slot")?;
    }
    Ok(Table {
        ctx: info.ctx,
        list,
        open,
        close: info.close,
        notes: info.notes,
    })
}

/// Why a source file could not be added.
#[cfg(feature = "loader")]
pub(crate) enum SourceFileError {
    /// The loader refused to map it.
    Open(String),
    /// It mapped and exports no `guatiao_source`.
    NotASource,
    /// Its entry point refused the configuration.
    Refused(Status, String),
    /// Its table was refused where it entered.
    Rejected(Rejected),
    /// It was read and checked, and its bytes cannot be placed as the
    /// registry's verified loading says.
    Unverifiable(String),
    /// The registry's check refused a library it imports, mapped first:
    /// that file, the digest of its bytes, the check's words.
    ImportRefused(std::path::PathBuf, String, String),
}

/// Maps a source file, asks its entry point for the table configured by
/// `config`, and reads it: its slots must lie in the file's code.
///
/// Safe to call for the reason [`open_library`] is: naming a file is
/// choosing to run it, which is the contract on
/// [`Registry::add_source_file`](crate::library::Registry::add_source_file).
#[cfg(feature = "loader")]
pub(crate) fn open_source_file(
    path: &std::path::Path,
    host: Host,
    config: &Value,
    search: crate::library::registry::ImportSearch,
    import_dirs: &[std::path::PathBuf],
) -> Result<Arc<SourceCell>, SourceFileError> {
    // SAFETY: naming a file is choosing to run it.
    let library =
        unsafe { super::image::map(path, search, import_dirs) }.map_err(SourceFileError::Open)?;
    // SAFETY: forwarded; `library` was just mapped.
    unsafe { enter_source(path, library, super::verify::Hold::default(), host, config) }
}

/// [`open_source_file`] for a file read and accepted by the registry's
/// check: the bytes read are what is mapped, held as
/// [`super::verify::map_read`] holds them.
#[cfg(feature = "loader")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn open_source_read(
    path: &std::path::Path,
    mut read: super::verify::ReadFile,
    verify: &crate::library::Verify,
    digest: &[u8; 32],
    host: Host,
    config: &Value,
    search: crate::library::registry::ImportSearch,
    import_dirs: &[std::path::PathBuf],
) -> Result<Arc<SourceCell>, SourceFileError> {
    use super::verify::MapError;
    // SAFETY: naming a file is choosing to run it, and the host's check
    // accepted these bytes.
    let (library, hold, _placed) =
        unsafe { super::verify::map_read(path, &mut read, verify, digest, search, import_dirs) }
            .map_err(|e| match e {
                MapError::Open(reason) => SourceFileError::Open(reason),
                MapError::Unverifiable(reason) => SourceFileError::Unverifiable(reason),
                MapError::Refused {
                    path,
                    sha256,
                    reason,
                } => SourceFileError::ImportRefused(path, sha256, reason),
            })?;
    // SAFETY: forwarded; `library` was just mapped.
    unsafe { enter_source(path, library, hold, host, config) }
}

/// Asks the entry point of a source file just mapped for its table and
/// reads it; the mapping and `hold` are kept with the source.
///
/// # Safety
///
/// `library` is a mapping of the source file at `path`.
#[cfg(feature = "loader")]
unsafe fn enter_source(
    path: &std::path::Path,
    library: libloading::Library,
    hold: super::verify::Hold,
    host: Host,
    config: &Value,
) -> Result<Arc<SourceCell>, SourceFileError> {
    // SAFETY: the symbol is absent, which is an answer, or has the
    // signature this crate defines for it.
    let entry = match unsafe { library.get::<SourceFn>(SOURCE_SYMBOL) } {
        Ok(entry) => *entry,
        Err(_) => {
            // Its initialisers ran; whatever they started may address it.
            core::mem::forget(library);
            return Err(SourceFileError::NotASource);
        }
    };
    let image = super::mapped::image(entry as usize);
    let mut out: *const SourceInfo = core::ptr::null();
    let mut err = ProviderError::none();
    let status = crate::exports::guard_with(Status::GUATIAO_ERR_INTERNAL, || {
        // SAFETY: the entry point's contract: the host block, a well-formed
        // value, writable out slots.
        unsafe { entry(host.as_raw(), config, &mut out, &mut err) }
    });
    if status != Status::GUATIAO_OK {
        core::mem::forget(library);
        let e = crate::library::kind::take_err(err, status);
        return Err(SourceFileError::Refused(status, e.message().to_string()));
    }
    drop(err);
    // SAFETY: from the entry point, valid for the registry's life by its
    // contract; the slots are checked against the image they came from.
    let table = match unsafe { read_source(out, Bounds::of(image.as_ref())) } {
        Ok(table) => table,
        Err(why) => {
            core::mem::forget(library);
            return Err(SourceFileError::Rejected(why));
        }
    };
    Ok(Arc::new(SourceCell {
        name: path.display().to_string(),
        imp: SourceImpl::Table(table),
        _mapping: Some(core::mem::ManuallyDrop::new(library)),
        _hold: hold,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn list_nothing(
        _: *mut c_void,
        _: *const HostInfo<'static>,
        _: *mut List,
        _: *mut ProviderError,
    ) -> Status {
        Status::GUATIAO_OK
    }

    unsafe extern "C" fn open_nothing(
        _: *mut c_void,
        _: *const HostInfo<'static>,
        _: Str,
        _: *mut *const LibraryInfo<'static>,
        _: *mut ProviderError,
    ) -> Status {
        Status::GUATIAO_ERR_NOT_FOUND
    }

    fn a_table(size: usize) -> SourceInfo {
        SourceInfo {
            struct_size: size as u32,
            abi_version: crate::library::ABI_VERSION,
            ctx: core::ptr::null_mut(),
            list: Some(list_nothing),
            open: Some(open_nothing),
            close: None,
            notes: None,
        }
    }

    #[test]
    fn a_table_is_refused_below_its_floor_without_its_slots_or_from_another_abi() {
        let short = a_table(SourceInfo::floor() - 1);
        assert!(SourceCell::table("s", &short).is_err());
        let mut unlisted = a_table(size_of::<SourceInfo>());
        unlisted.list = None;
        assert!(SourceCell::table("s", &unlisted).is_err());
        let mut other = a_table(size_of::<SourceInfo>());
        other.abi_version = 7;
        assert!(matches!(
            SourceCell::table("s", &other),
            Err(Rejected::UnsupportedAbi { declared: 7 })
        ));
        assert!(SourceCell::table("s", core::ptr::null()).is_err());
        assert!(SourceCell::table("s", &a_table(size_of::<SourceInfo>())).is_ok());
    }

    #[test]
    fn an_entry_that_is_not_a_candidate_is_named_and_the_rest_still_count() {
        let mut list = List::new();
        let mut good = Map::new();
        good.set("id", "a");
        good.set("stamp", "1");
        list.push(good);
        list.push(Value::from(5i64));
        let mut nameless = Map::new();
        nameless.set("stamp", "2");
        list.push(nameless);
        let (found, wrong) = read_candidates(&list);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id(), "a");
        assert_eq!(wrong.len(), 2, "{wrong:?}");
    }

    #[test]
    fn a_note_needs_its_text_and_the_rest_still_count() {
        let mut list = List::new();
        let mut whole = Map::new();
        whole.set("text", "the source as a whole");
        list.push(whole);
        let mut detailed = Map::new();
        detailed.set("subject", "peer");
        detailed.set("text", "about one peer");
        let mut detail = Map::new();
        detail.set("setting", "allow_resumption");
        detailed.set("detail", detail.clone());
        list.push(detailed);
        list.push(Value::from(5i64));
        let mut wordless = Map::new();
        wordless.set("subject", "peer");
        list.push(wordless);
        let mut empty = Map::new();
        empty.set("text", "");
        list.push(empty);
        let mut numbered = Map::new();
        numbered.set("text", "words");
        numbered.set("subject", 3i64);
        list.push(numbered);
        let mut flat = Map::new();
        flat.set("text", "words");
        flat.set("detail", "not a map");
        list.push(flat);
        let (found, wrong) = read_notes(&list);
        assert_eq!(
            found,
            [
                Note::new("", "the source as a whole"),
                Note::new("peer", "about one peer").with_detail(detail)
            ]
        );
        assert_eq!(wrong.len(), 5, "{wrong:?}");
        assert!(wrong[0].starts_with("note 2 "), "{wrong:?}");
    }

    unsafe extern "C" fn notes_refused(
        _: *mut c_void,
        _: *mut List,
        err: *mut ProviderError,
    ) -> Status {
        // SAFETY: the test's own `err`, writable.
        unsafe {
            err.write(ProviderError::new(
                Status::GUATIAO_ERR_GONE,
                "the shelf is closed",
            ))
        };
        Status::GUATIAO_ERR_GONE
    }

    /// A table with no `notes` slot answers no notes, and one whose slot
    /// refuses is a failed answer, not an empty one: the registry keeps
    /// the notes it has told.
    #[test]
    fn a_tables_notes_slot_is_absent_or_answers() {
        let silent = SourceCell::table("s", &a_table(size_of::<SourceInfo>())).expect("a table");
        assert_eq!(silent.notes(), Ok((Vec::new(), Vec::new())));
        let mut refusing = a_table(size_of::<SourceInfo>());
        refusing.notes = Some(notes_refused);
        let refusing = SourceCell::table("s", &refusing).expect("a table");
        let failed = refusing.notes().expect_err("a failed answer");
        assert!(failed.contains("could not tell its notes"), "{failed}");
        assert!(failed.contains("the shelf is closed"), "{failed}");
    }
}
