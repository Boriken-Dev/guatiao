// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Once records cross a slot in an image, the library's `unload` answers
//! busy for good: the code releasing one may be the library's, on any
//! thread. Its own binary, since the note is the image's.

#![cfg(feature = "provider")]

use guatiao::library::kind::ProviderDecl;
use guatiao::library::{Object, ProviderError};

#[derive(guatiao::RecordLayout, Default)]
#[repr(C)]
pub struct Mark {
    at: u64,
}

// SAFETY: a plain number; the layout is the derive's.
unsafe impl guatiao::Record for Mark {}

#[guatiao::kind(object, records(Mark = 0x45b4_574b))]
pub trait Stream: Send {
    /// Marks every slot with its index.
    fn marks(&mut self, marks: &mut [Mark]) -> Result<u64, ProviderError>;
}

/// Reaches `Stream` only through what it answers.
#[guatiao::kind]
pub trait Streams: Send + Sync {
    /// A new stream.
    fn open(&self) -> Result<Object<dyn Stream>, ProviderError>;
}

/// Reaches neither.
#[guatiao::kind]
pub trait Plain: Send + Sync {
    /// A number.
    fn n(&self) -> u32;
}

struct Marker;

impl Stream for Marker {
    fn marks(&mut self, marks: &mut [Mark]) -> Result<u64, ProviderError> {
        for (i, m) in marks.iter_mut().enumerate() {
            *m = Mark { at: i as u64 };
        }
        Ok(marks.len() as u64)
    }
}

#[derive(Default, guatiao::Provider)]
#[provider(Streams)]
pub struct Opener;

impl Streams for Opener {
    fn open(&self) -> Result<Object<dyn Stream>, ProviderError> {
        Ok(Marker.into_object())
    }
}

#[derive(Default, guatiao::Provider)]
#[provider(Plain)]
pub struct Number;

impl Plain for Number {
    fn n(&self) -> u32 {
        7
    }
}

fn live<P: ProviderDecl>() -> usize {
    P::live(&mut Vec::new())
}

#[test]
fn records_crossing_once_keep_the_library_busy_for_good() {
    assert_eq!(live::<Opener>(), 0);
    let stream = Opener.open().expect("opened");
    assert_eq!(live::<Opener>(), 1, "an object alive");
    drop(stream);
    assert_eq!(live::<Opener>(), 0, "nothing alive, nothing crossed");

    let mut stream = Opener.open().expect("opened");
    let mut marks: Vec<Mark> = (0..3).map(|_| Mark::default()).collect();
    assert_eq!(stream.marks(&mut marks).expect("marked"), 3);
    assert_eq!(marks[2].at, 2);
    drop(stream);
    drop(marks);
    assert_eq!(
        live::<Opener>(),
        1,
        "records crossed: busy with no object alive, and for good"
    );
    assert_eq!(
        live::<Number>(),
        0,
        "a provider reaching no such kind is not"
    );
}
