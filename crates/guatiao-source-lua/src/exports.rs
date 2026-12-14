// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! `guatiao_source`: this file as a source of Lua libraries.

use alloc::sync::Arc;

use guatiao::library::{Host, ProviderError};
use guatiao_bridge::{BridgeSettings, BridgeSource, NoSettings};
use guatiao_libffi::Libffi;

use crate::engine::LuaEngine;

/// Starts the Lua state on a thread of its own for the source's life.
fn start(
    host: Host,
    settings: BridgeSettings<NoSettings>,
) -> Result<BridgeSource<LuaEngine>, ProviderError> {
    Ok(
        BridgeSource::pinned(host, settings, "guatiao-source-lua")?
            .with_mechanism(Arc::new(Libffi)),
    )
}

guatiao::source!(
    serves = "lua",
    settings = BridgeSettings<NoSettings>,
    make = start
);

#[cfg(test)]
mod tests {
    use guatiao::Schema;
    use guatiao_bridge::{BridgeSettings, NoSettings};

    /// A configuration that sets nothing gives nothing up.
    #[test]
    fn the_defaults_weaken_nothing() {
        let schema = BridgeSettings::<NoSettings>::schema().expect("a schema");
        let inlined = guatiao::schema::inline_refs(&schema).expect("inlined");
        let root = guatiao::schema::SchemaRef::new(&inlined).expect("an object");
        let told = guatiao::schema::weakened(root, &guatiao::Map::new().into()).expect("walked");
        assert!(told.is_empty(), "{told:?}");
    }
}
