// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `guatiao_source`: this file as a source of WebAssembly libraries.

use alloc::sync::Arc;

use guatiao::library::{Host, ProviderError};
use guatiao_bridge::{BridgeSettings, BridgeSource, NoSettings};
use guatiao_libffi::Libffi;

use crate::engine::WasmEngine;

/// Starts wasmtime for the source's life; every caller's thread calls it.
fn start(
    host: Host,
    settings: BridgeSettings<NoSettings>,
) -> Result<BridgeSource<WasmEngine>, ProviderError> {
    Ok(BridgeSource::shared(host, settings)?.with_mechanism(Arc::new(Libffi)))
}

guatiao::source!(
    serves = "wasm",
    settings = BridgeSettings<NoSettings>,
    make = start
);

#[cfg(test)]
mod tests {
    use guatiao::Schema;
    use guatiao_bridge::{BridgeSettings, NoSettings};

    /// A configuration that sets nothing differs from the defaults nowhere.
    #[test]
    fn a_configuration_that_sets_nothing_differs_nowhere() {
        let schema = BridgeSettings::<NoSettings>::schema().expect("a schema");
        let inlined = guatiao::schema::inline_refs(&schema).expect("inlined");
        let root = guatiao::schema::SchemaRef::new(&inlined).expect("an object");
        let told =
            guatiao::schema::differences(root, &guatiao::Map::new().into(), None, "[secret]")
                .expect("walked");
        assert!(told.is_empty(), "{told:?}");
    }
}
