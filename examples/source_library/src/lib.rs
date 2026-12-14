// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A source written in Rust: one greeter library per entry of its
//! configuration's `greetings` map (`{"hi": "hello"}` serves a library
//! `hi` whose provider `hi_greeter` greets with "hello"), and the words of
//! its optional `note`, told as a note about the whole source with the
//! detail `{"said": "by Rust"}`; `fail_list` and `fail_notes`, words each
//! of which makes the source refuse to list, or to tell its notes, with
//! them. The source is a
//! [`Source`] like any a Rust host links; `guatiao::source!` makes this
//! file one any host adds, in any language. Its settings are a type
//! ([`ShelfSettings`]), declared to a host as the JSON Schema committed in
//! `include/greeters.settings.json`: a host reads it before it maps the
//! file, and a configuration that does not fit never reaches `start`.

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::sync::Arc;

use greeter_kind::{Greeter, GreeterVtable};
use guatiao::library::kind::{LibraryParts, ProviderParts};
use guatiao::library::{Candidate, Host, KindTable, LocalLibrary, Note, ProviderError, Source};
use guatiao::{Map, Status};

/// One library's greeter: its word.
struct Hello {
    word: String,
}

impl Greeter for Hello {
    fn greet(&self, name: &str) -> Result<Map, ProviderError> {
        if name.is_empty() {
            return Err(ProviderError::new(
                Status::GUATIAO_ERR_BAD_VALUE,
                "nobody to greet",
            ));
        }
        let mut answer = Map::new();
        answer.set("greeting", format!("{}, {name}", self.word).as_str());
        Ok(answer)
    }
}

static TABLE: GreeterVtable = GreeterVtable::of::<Hello>();

/// The libraries the configuration names, and their words.
struct Shelf {
    greetings: Vec<(String, String)>,
    note: Option<String>,
    fail_list: Option<String>,
    fail_notes: Option<String>,
}

impl Source for Shelf {
    fn list(&self, _host: Host) -> Result<Vec<Candidate>, ProviderError> {
        if let Some(words) = &self.fail_list {
            return Err(ProviderError::new(Status::GUATIAO_ERR_GONE, words));
        }
        Ok(self
            .greetings
            .iter()
            .map(|(id, word)| {
                Candidate::new(id.as_str(), "1.0.0", vec!["greeter".into()], word.as_str())
            })
            .collect())
    }

    fn open(&self, _host: Host, id: &str) -> Result<LocalLibrary<'static>, ProviderError> {
        let (_, word) = self
            .greetings
            .iter()
            .find(|(known, _)| known == id)
            .ok_or_else(|| ProviderError::new(Status::GUATIAO_ERR_NOT_FOUND, "no such library"))?;
        // The greeter the table's `ctx` names, kept with the provider.
        let hello = Arc::new(Hello { word: word.clone() });
        let provider = ProviderParts::builder(&format!("{id}_greeter"))
            .kinds(&["greeter"])
            .table(KindTable::new(
                "greeter",
                (&TABLE as *const GreeterVtable).cast(),
                size_of::<GreeterVtable>(),
            ))
            .ctx(Arc::as_ptr(&hello).cast_mut().cast())
            .keep(hello)
            .build();
        Ok(LibraryParts::new(id, "1.0.0", vec![provider]).into())
    }

    fn notes(&self) -> Result<Vec<Note>, ProviderError> {
        if let Some(words) = &self.fail_notes {
            return Err(ProviderError::new(Status::GUATIAO_ERR_GONE, words));
        }
        let mut detail = Map::new();
        detail.set("said", "by Rust");
        Ok(self
            .note
            .iter()
            .map(|words| Note::new("", words.as_str()).with_detail(detail.clone()))
            .collect())
    }
}

/// What the source reads from its configuration, declared to a host as the
/// schema in `include/greeters.settings.json`.
#[derive(guatiao::Schema, guatiao::FromValue)]
pub struct ShelfSettings {
    /// The libraries to serve: each id, and the word its greeter greets with.
    greetings: BTreeMap<String, String>,
    /// Words the source tells its host as a note about the whole source.
    #[schema(min_length = 1)]
    note: Option<String>,
    /// Words that make the source refuse to list, with them.
    #[schema(min_length = 1)]
    fail_list: Option<String>,
    /// Words that make the source refuse to tell its notes, with them.
    #[schema(min_length = 1)]
    fail_notes: Option<String>,
}

fn start(_host: Host, settings: ShelfSettings) -> Result<Shelf, ProviderError> {
    Ok(Shelf {
        greetings: settings.greetings.into_iter().collect(),
        note: settings.note,
        fail_list: settings.fail_list,
        fail_notes: settings.fail_notes,
    })
}

guatiao::source!(serves = "greeters", settings = ShelfSettings, make = start);
