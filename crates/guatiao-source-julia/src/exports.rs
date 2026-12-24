// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The `extern "C"` surface: the source's entry point, and the descriptor
//! a Julia library built.

use guatiao::library::{Host, LibraryInfo, LocalLibrary, ProviderError};
use guatiao_bridge::{BridgeError, BridgeSettings, BridgeSource};

use crate::engine::Julia;
use crate::settings::JlSettings;

/// A source over the one Julia of the process, which starts when its
/// first library opens.
fn start(
    host: Host,
    settings: BridgeSettings<JlSettings>,
) -> Result<BridgeSource<Julia>, ProviderError> {
    Ok(BridgeSource::shared(host, settings)?)
}

guatiao::source!(
    serves = "julia",
    settings = BridgeSettings<JlSettings>,
    make = start
);

/// The library descriptor at `address`: what `Guatiao.library_of` built for
/// the package just opened.
pub(crate) fn descriptor(address: usize) -> Result<LocalLibrary<'static>, BridgeError> {
    if address == 0 || !address.is_multiple_of(align_of::<LibraryInfo<'static>>()) {
        return Err(BridgeError::engine(
            "the Julia library answered no descriptor",
        ));
    }
    // SAFETY: the address of the `guatiao_library_info` the Julia binding
    // built for the package just opened. It keeps the structure and every
    // function it names for the process: a Julia module is never unloaded.
    let info = unsafe { &*core::ptr::with_exposed_provenance::<LibraryInfo<'static>>(address) };
    Ok(LocalLibrary::Borrowed(info))
}
