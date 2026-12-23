// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! An object kind that lends records, and a provider kind opening it: what
//! a host and a library, in Rust or in C, both compile against.
//!
//! A [`Span`] is a run of bytes its library owns. The library writes spans
//! into the caller's slice ([`Spans::next`]); whoever holds a span last
//! drops it, on any thread, after the object that wrote it is gone too,
//! and the drop gives the bytes back through the [`SpanOwner`] table the
//! span names: the library's own code. Only Rust and C carry these kinds.
//! A library through which a span has crossed stays mapped: its `unload`
//! answers busy from the first one on.

use guatiao::library::{Object, ProviderError};

/// How a span's bytes go back to the library that made them: a table of
/// that library's, which outlives every span naming it.
#[repr(C)]
pub struct SpanOwner {
    /// `sizeof(SpanOwner)` as the library compiled it; a release reads
    /// no field past it.
    pub size: usize,
    /// Gives back `data` and `len`, once per span, on any thread.
    pub release: Option<unsafe extern "C" fn(data: *mut u8, len: usize)>,
}

/// A span's fields, as C writes them: the bytes, their length, and the
/// table they go back through (null for an empty span).
#[derive(guatiao::RecordLayout)]
#[repr(C)]
pub struct SpanRaw {
    /// The first byte, or null.
    pub data: *mut u8,
    /// How many bytes.
    pub len: usize,
    /// The library's table, or null when nothing is owned.
    pub owner: *const SpanOwner,
}

/// A run of bytes a library owns, given back through its owner's table
/// when dropped. An empty span ([`Span::default`]) owns nothing.
#[derive(guatiao::RecordLayout)]
#[repr(transparent)]
pub struct Span(SpanRaw);

// SAFETY: a span names bytes no one else holds and a table that stays
// valid until the span is released; dropping it on another thread is
// what the table is for.
unsafe impl Send for Span {}

// SAFETY: every span safe code can make is empty, or was made by
// `from_raw_parts`, whose caller promises the bytes and the table stay
// valid until the span is released, whatever the call, object and
// thread. A span a peer wrote is one of these too.
unsafe impl guatiao::Record for Span {}

impl Default for Span {
    fn default() -> Span {
        Span(SpanRaw {
            data: core::ptr::null_mut(),
            len: 0,
            owner: core::ptr::null(),
        })
    }
}

impl Span {
    /// A span owning `len` bytes at `data`, given back through `owner`.
    ///
    /// # Safety
    ///
    /// `data` holds `len` bytes no one else frees, and `owner` (with its
    /// `release`) stays valid until the span is released, on any thread.
    pub unsafe fn from_raw_parts(data: *mut u8, len: usize, owner: &'static SpanOwner) -> Span {
        Span(SpanRaw { data, len, owner })
    }

    /// The bytes it holds.
    pub fn bytes(&self) -> &[u8] {
        if self.0.data.is_null() || self.0.len == 0 {
            return &[];
        }
        // SAFETY: a span's data holds its len bytes until it is released.
        unsafe { core::slice::from_raw_parts(self.0.data, self.0.len) }
    }

    /// Whether it owns nothing.
    pub fn is_empty(&self) -> bool {
        self.0.owner.is_null()
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        // SAFETY: a non-null owner is valid until this release.
        let Some(owner) = (unsafe { self.0.owner.as_ref() }) else {
            return;
        };
        if owner.size < core::mem::size_of::<SpanOwner>() {
            return;
        }
        if let Some(release) = owner.release {
            // SAFETY: the owner's release takes back what it lent, once.
            unsafe { release(self.0.data, self.0.len) }
        }
    }
}

/// The pieces of a text, as spans its library owns.
#[guatiao::kind(object, records(Span = 0xa88f_5141))]
pub trait Spans: Send {
    /// Writes the next pieces into `spans` from the first slot on (each
    /// write drops what the slot held), answering how many; 0 at the end.
    /// After an error, every slot is a span still: those written included.
    fn next(&mut self, spans: &mut [Span]) -> Result<u64, ProviderError>;
}

/// Splits a text into spans.
#[guatiao::kind]
pub trait Splitter: Send + Sync {
    /// The words of `text`, as spans this library owns.
    fn split(&self, text: &str) -> Result<Object<dyn Spans>, ProviderError>;
    /// How many spans this library has taken back.
    fn released(&self) -> u64;
}

/// The kinds a host starts from, for a description of this crate's kinds:
/// the splitter, and the spans it opens.
pub const KINDS: &[guatiao::library::kind::Describe] =
    &[<dyn Splitter as guatiao::library::Kind>::describe];
