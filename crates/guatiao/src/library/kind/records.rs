// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Records: plain `repr(C)` structs an object kind's slot lends as a
//! writable slice, and the layout number both sides of a table agree on.

use super::*;

/// The shape of a `repr(C)` record, as `#[derive(RecordLayout)]` states it:
/// a number both sides of a table compare before a slice of it crosses.
///
/// Derived, never written by hand: the derive checks each field is one a
/// peer in C cannot make invalid (an integer of a fixed size, `usize`,
/// `isize`, `f32`, `f64`, a raw pointer, an `Option` of an `extern "C"`
/// function, an array of these, or another record), and computes
/// [`LAYOUT`](RecordLayout::LAYOUT) from the fields in order.
///
/// ```
/// #[derive(guatiao::RecordLayout)]
/// #[repr(C)]
/// struct Span {
///     start: u64,
///     len: u32,
/// }
///
/// use guatiao::RecordLayout;
/// // FNV-1a over `start:u64,len:u32`.
/// assert_eq!(<Span as RecordLayout>::LAYOUT, guatiao::library::kind::fnv1a("start:u64,len:u32"));
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a record",
    label = "a record's field is an integer, a float, a raw pointer, an `Option` of an `extern \"C\"` function, an array of these, or a type deriving `RecordLayout`",
    note = "an enum, `bool`, `char` or a reference is none of these: a peer in C can write bits that are none of its values"
)]
pub trait RecordLayout: Sized {
    /// FNV-1a (32-bit) over the fields in order, each `name:type`, joined
    /// by `,`. A type is `i8` to `i64`, `u8` to `u64`, `usize`, `isize`,
    /// `f32`, `f64`, `ptr` for any raw pointer, `fn` for an optional
    /// function, `[N]` before an array's element, and `{xxxxxxxx}` (eight
    /// lowercase hex digits) for a nested record's own number. A
    /// `repr(transparent)` record has the number of the record inside it.
    const LAYOUT: u32;
}

/// A record that may cross a kind's slot, lent as a writable slice.
///
/// # Safety
///
/// - Every value of the type safe code can make may be handed to a peer,
///   which may follow what it points at.
/// - A value a peer wrote into a slot is one of these too.
/// - What a record points at stays valid until the record is released,
///   whatever the call, the object and the thread that release it.
/// - Its [`RecordLayout`] is the derive's.
pub unsafe trait Record: RecordLayout + Send + 'static {}

/// Borrowed **writable** records: a pointer and a length. The argument an
/// object kind's `&mut [R]` crosses as; in C, `guatiao_records_<R>`, the
/// shape of `guatiao_bytes_mut`.
///
/// Every element is initialised for the whole call: an empty slot is a
/// value of the record. Writing into a slot drops what was there, on the
/// side that writes.
#[repr(C)]
#[derive(Debug)]
pub struct RecordsMut<'a, R> {
    /// First record. May be null when `len` is 0.
    ptr: *mut R,
    /// How many records.
    len: usize,
    /// What the view borrows, for the compiler; nothing in C.
    _borrows: PhantomData<&'a mut [R]>,
}

impl<'a, R: Record> RecordsMut<'a, R> {
    /// A view of records this program holds and lends to be written.
    pub fn new(records: &'a mut [R]) -> RecordsMut<'a, R> {
        RecordsMut {
            ptr: records.as_mut_ptr(),
            len: records.len(),
            _borrows: PhantomData,
        }
    }

    /// A view described by hand, checked when it becomes a slice.
    ///
    /// # Safety
    ///
    /// `len` is 0, or `ptr`, when it is non-null and aligned for `R`,
    /// addresses `len` initialised records writable for `'a` and reached
    /// by nothing else meanwhile.
    pub const unsafe fn from_raw_parts(ptr: *mut R, len: usize) -> RecordsMut<'a, R> {
        RecordsMut {
            ptr,
            len,
            _borrows: PhantomData,
        }
    }

    /// The first record. May be null when `len` is 0.
    pub const fn ptr(&self) -> *mut R {
        self.ptr
    }

    /// How many records.
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Whether it views nothing.
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl<'a, R: Record> From<&'a mut [R]> for RecordsMut<'a, R> {
    fn from(records: &'a mut [R]) -> RecordsMut<'a, R> {
        RecordsMut::new(records)
    }
}

/// The records to write. Length 0 views nothing, whatever the pointer; a
/// null or misaligned pointer, or a length no allocation can hold, is
/// `GUATIAO_ERR_BAD_VALUE`. Constant work: no element is read.
impl<'a, R: Record> TryFrom<RecordsMut<'a, R>> for &'a mut [R] {
    type Error = ProviderError;

    fn try_from(view: RecordsMut<'a, R>) -> Result<&'a mut [R], ProviderError> {
        if view.len == 0 {
            return Ok(&mut []);
        }
        let refuse = |why: &str| Err(ProviderError::new(Status::GUATIAO_ERR_BAD_VALUE, why));
        if view.ptr.is_null() {
            return refuse("a slice of records is null with a length");
        }
        if !view.ptr.cast::<u8>().addr().is_multiple_of(align_of::<R>()) {
            return refuse("a slice of records is not aligned for its record");
        }
        let fits = view
            .len
            .checked_mul(size_of::<R>())
            .filter(|&bytes| bytes <= isize::MAX as usize)
            .and_then(|bytes| view.ptr.addr().checked_add(bytes))
            .is_some();
        if !fits {
            return refuse("a slice of records is longer than any allocation");
        }
        // SAFETY: non-null, aligned and inside the address space, checked
        // above; the rest is what `new` or `from_raw_parts` promised.
        Ok(unsafe { core::slice::from_raw_parts_mut(view.ptr, view.len) })
    }
}

/// The pieces `#[derive(RecordLayout)]` and `#[guatiao::kind]` build a
/// layout number and its check from, each a `const fn`.
#[doc(hidden)]
pub mod layout {
    /// FNV-1a's offset basis: the hash of nothing.
    pub const fn start() -> u32 {
        0x811c_9dc5
    }

    /// `hash` extended by `text`.
    pub const fn text(mut hash: u32, text: &str) -> u32 {
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            hash ^= bytes[i] as u32;
            hash = hash.wrapping_mul(0x0100_0193);
            i += 1;
        }
        hash
    }

    /// `hash` extended by `n` in decimal: an array's length.
    pub const fn decimal(hash: u32, n: usize) -> u32 {
        let mut digits = [0u8; 20];
        let mut at = digits.len();
        let mut n = n;
        loop {
            at -= 1;
            digits[at] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        let (_, used) = digits.split_at(at);
        match core::str::from_utf8(used) {
            Ok(s) => text(hash, s),
            Err(_) => hash,
        }
    }

    /// Eight lowercase hex digits.
    const fn hex(n: u32) -> [u8; 8] {
        let mut out = [0u8; 8];
        let mut i = 0;
        while i < 8 {
            let nibble = ((n >> (28 - 4 * i)) & 0xf) as u8;
            out[i] = if nibble < 10 {
                b'0' + nibble
            } else {
                b'a' + nibble - 10
            };
            i += 1;
        }
        out
    }

    /// `hash` extended by a nested record, `{xxxxxxxx}` of its number.
    pub const fn nested(hash: u32, layout: u32) -> u32 {
        let digits = hex(layout);
        let hash = text(hash, "{");
        let hash = match core::str::from_utf8(&digits) {
            Ok(s) => text(hash, s),
            Err(_) => hash,
        };
        text(hash, "}")
    }

    /// Stops the build unless a pointer of type `P` is an address alone.
    pub const fn thin<P>() {
        assert!(
            size_of::<P>() == size_of::<usize>(),
            "a pointer in a record is an address alone: one to a slice, a `str` or a `dyn` trait \
             carries a length or a table a peer in C can write as neither"
        );
    }

    /// Stops the build unless `R` is a [`Record`](super::Record).
    pub const fn is_record<R: super::Record>() {}

    /// Stops the build when a kind's `records(Name = 0x...)` is not the
    /// record's number, saying which number is.
    pub const fn check(name: &str, written: u32, actual: u32) {
        if written == actual {
            return;
        }
        const HEAD: &[u8] = b"the layout written for the record `";
        const MID: &[u8] = b"` is not its own: write `records(";
        const EQ: &[u8] = b" = 0x";
        const TAIL: &[u8] = b")`, and check what a peer built with the old one will read";
        let mut buf = [0u8; 512];
        let mut at = 0;
        let parts: [&[u8]; 6] = [
            HEAD,
            name.as_bytes(),
            MID,
            name.as_bytes(),
            EQ,
            &hex(actual),
        ];
        let mut p = 0;
        while p < parts.len() {
            let part = parts[p];
            let mut i = 0;
            while i < part.len() && at < buf.len() {
                buf[at] = part[i];
                at += 1;
                i += 1;
            }
            p += 1;
        }
        let mut i = 0;
        while i < TAIL.len() && at < buf.len() {
            buf[at] = TAIL[i];
            at += 1;
            i += 1;
        }
        let (used, _) = buf.split_at(at);
        match core::str::from_utf8(used) {
            Ok(message) => panic!("{}", message),
            Err(_) => panic!("the layout written for a record is not its own"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::layout::*;
    use super::*;

    #[test]
    fn the_pieces_hash_as_the_spelling_does() {
        let h = text(start(), "parts:[");
        let h = decimal(h, 4);
        let h = text(h, "]");
        let h = nested(h, 0x0a1b_2c3d);
        assert_eq!(h, fnv1a("parts:[4]{0a1b2c3d}"));
        assert_eq!(decimal(start(), 0), fnv1a("0"));
        assert_eq!(decimal(start(), usize::MAX), fnv1a(&usize::MAX.to_string()));
    }

    #[test]
    fn the_same_number_passes_the_check() {
        check("Unit", 7, 7);
    }

    #[test]
    #[should_panic(expected = "write `records(Unit = 0x0000002a)`")]
    fn another_number_names_the_right_one() {
        check("Unit", 7, 42);
    }
}
