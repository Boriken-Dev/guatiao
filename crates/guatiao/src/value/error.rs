// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Why a write was refused, and how deep any walk follows. Reading fails
//! for a different question and reports
//! [`MapError`](super::convert::MapError).

#![forbid(unsafe_code)]

use super::alloc::AllocError;

/// How deep the recursive walks follow: merging, schema checking and the
/// serde formats. Copying, comparing and freeing are loops and have no
/// such limit.
///
/// Far above any real configuration tree and far below what would
/// exhaust a stack, so a hostile one is an error rather than a dead
/// process: a stack overflow on Windows is not catchable.
pub const MAX_DEPTH: u32 = 128;

/// Why a mutation was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ValueError {
    /// The allocator could not satisfy the request, or was itself unusable.
    Alloc(AllocError),
    /// Text offered as a number did not match the JSON number grammar
    /// (RFC 8259 section 6). See [`Number::new`](crate::Number::new).
    NotANumber,
    /// A key, or the text of a string value, was not valid UTF-8.
    /// Refused where it is offered, because a lossy conversion does not
    /// fail -- it **renames the key**.
    NotUtf8,
    /// The operation does not apply to this value's kind — pushing to
    /// something that is not a list, say.
    WrongKind,
    /// The tag is not one this build knows. Skip this value; do not stop.
    UnknownTag(u32),
    /// An index was past the end.
    OutOfRange,
    /// The tree is nested deeper than [`MAX_DEPTH`].
    TooDeep,
    /// A key was declared twice where each must be one: two fields of a
    /// schema under one name.
    DuplicateKey,
    /// The value has no spelling in the form it is written as: a date or
    /// a time that is not on the calendar or the clock (February 30,
    /// 24:00), one outside the years 0000 to 9999, which RFC 3339 cannot
    /// write, or a [`Span`](crate::Span) with calendar units or a sign,
    /// which a `Duration` cannot hold.
    Unrepresentable,
    /// A placeholder stood where a secret was to be put back and the
    /// stored value has nothing there. See
    /// [`unredact`](crate::schema::unredact).
    Unpaired,
    /// Text was refused by the grammar it was read with, at byte `at`.
    /// Says what was expected there and never quotes the text.
    Unparsed {
        /// The byte offset the reading stopped at.
        at: usize,
        /// What would have been accepted there, phrased for a person.
        expected: &'static str,
    },
}

impl From<AllocError> for ValueError {
    fn from(e: AllocError) -> ValueError {
        ValueError::Alloc(e)
    }
}

impl core::fmt::Display for ValueError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ValueError::Alloc(e) => write!(f, "{e}"),
            ValueError::NotANumber => f.write_str("not a JSON number (RFC 8259 section 6)"),
            ValueError::NotUtf8 => f.write_str("not valid UTF-8"),
            ValueError::WrongKind => f.write_str("the value is not of the kind this needs"),
            ValueError::UnknownTag(t) => write!(f, "tag {t} is not one this build knows"),
            ValueError::OutOfRange => f.write_str("the index is past the end"),
            ValueError::TooDeep => write!(f, "nested deeper than {MAX_DEPTH}"),
            ValueError::DuplicateKey => f.write_str("a key was declared twice"),
            ValueError::Unrepresentable => {
                f.write_str("the value has no spelling in the form it is written as")
            }
            ValueError::Unpaired => {
                f.write_str("a placeholder stands where the stored value has nothing")
            }
            ValueError::Unparsed { at, expected } => {
                write!(f, "refused at byte {at}: expected {expected}")
            }
        }
    }
}

impl core::error::Error for ValueError {}

/// Text that is not UTF-8, however it was found.
impl From<core::str::Utf8Error> for ValueError {
    fn from(_: core::str::Utf8Error) -> ValueError {
        ValueError::NotUtf8
    }
}
