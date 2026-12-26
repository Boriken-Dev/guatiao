// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! A library whose slots take a value that may be nothing. `keep` reads an
//! `Option<i64>`, described as a plain borrowed value: a caller's nothing
//! is a null value, read as `None`. `keep_if` takes an `Option<&Value>`,
//! described as `nullable`: there a caller's nothing is no value at all.
extern crate alloc;

use alloc::format;
use alloc::string::String;

use guatiao::library::ProviderError;
use guatiao::{Provider, Status, Tag, Value};

/// Says which value it was lent for the call.
#[guatiao::kind]
pub trait Keeper: Send + Sync {
    /// What it was given, as text.
    fn keep(&self, value: Option<i64>) -> Result<String, ProviderError>;
    /// What it was given, as text, or that it was given nothing.
    fn keep_if(&self, value: Option<&Value>) -> Result<String, ProviderError>;
}

/// Answers `none`, `nothing`, `null` or `number N`.
#[derive(Default, Provider)]
#[provider(Keeper)]
pub struct Keeps;

impl Keeper for Keeps {
    fn keep(&self, value: Option<i64>) -> Result<String, ProviderError> {
        Ok(value.map_or_else(|| String::from("none"), |n| format!("number {n}")))
    }

    fn keep_if(&self, value: Option<&Value>) -> Result<String, ProviderError> {
        let Some(value) = value else {
            return Ok(String::from("nothing"));
        };
        if value.tag()? == Tag::GUATIAO_NULL {
            return Ok(String::from("null"));
        }
        let n = i64::try_from(value)
            .map_err(|_| ProviderError::new(Status::GUATIAO_ERR_BAD_VALUE, "not an integer"))?;
        Ok(format!("number {n}"))
    }
}

guatiao::providers!(Keeps);
