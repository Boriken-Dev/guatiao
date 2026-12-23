// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The words of a text, as spans this library owns. Each word is a boxed
//! slice of this library's allocator; the span carries it out, and its
//! release, this library's own function, frees it on whichever thread the
//! span is dropped, after the object that wrote it may be gone.

use core::sync::atomic::{AtomicU64, Ordering};

use guatiao::Provider;
use guatiao::library::{Object, ProviderError};
use record_kind::{Span, SpanOwner, Spans, Splitter};

/// How many spans this library has taken back.
static RELEASED: AtomicU64 = AtomicU64::new(0);

/// The table every span this library lends goes back through.
static OWNER: SpanOwner = SpanOwner {
    size: core::mem::size_of::<SpanOwner>(),
    release: Some(release),
};

/// Frees a word `span` made.
///
/// # Safety
///
/// `data` and `len` are a span's that `span` made, released once.
unsafe extern "C" fn release(data: *mut u8, len: usize) {
    // SAFETY: `span` leaked exactly this boxed slice.
    drop(unsafe { Box::from_raw(core::ptr::slice_from_raw_parts_mut(data, len)) });
    RELEASED.fetch_add(1, Ordering::Relaxed);
}

/// A span owning a copy of `word`.
fn span(word: &str) -> Span {
    let bytes: Box<[u8]> = word.as_bytes().into();
    let len = bytes.len();
    let data = Box::into_raw(bytes).cast::<u8>();
    // SAFETY: the box is leaked to the span, and `OWNER` is static.
    unsafe { Span::from_raw_parts(data, len, &OWNER) }
}

/// Splits on whitespace.
#[derive(Default, Provider)]
#[provider(Splitter)]
pub struct Words;

impl Splitter for Words {
    fn split(&self, text: &str) -> Result<Object<dyn Spans>, ProviderError> {
        let words = text.split_whitespace().map(str::to_owned).collect();
        Ok(Pieces { words, at: 0 }.into_object())
    }

    fn released(&self) -> u64 {
        RELEASED.load(Ordering::Relaxed)
    }
}

/// The words still to lend.
struct Pieces {
    words: Vec<String>,
    at: usize,
}

impl Spans for Pieces {
    fn next(&mut self, spans: &mut [Span]) -> Result<u64, ProviderError> {
        let mut written = 0u64;
        for slot in spans.iter_mut() {
            let Some(word) = self.words.get(self.at) else {
                break;
            };
            // The span the slot held is released here, as any drop does.
            *slot = span(word);
            self.at += 1;
            written += 1;
        }
        Ok(written)
    }
}

guatiao::providers!(Words);
