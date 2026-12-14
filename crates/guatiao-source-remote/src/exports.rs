// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The source file any host adds: `guatiao_source` over [`RemoteSource`],
//! configured as [`RemoteSettings`] says, the schema committed in
//! `include/remote.settings.json`.

use guatiao::library::{Host, ProviderError};

use crate::client::RemoteSource;
use crate::config::RemoteSettings;

fn start(_host: Host, settings: RemoteSettings) -> Result<RemoteSource, ProviderError> {
    RemoteSource::from_settings(settings)
}

guatiao::source!(serves = "remote", settings = RemoteSettings, make = start);
