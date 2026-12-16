// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Must disagree with vault.kinds.json: `pin` is described sensitive,
// declared here without `_sensitive`.

GUATIAO_KIND(vault, vault_vtable,
             (required_sensitive, read, guatiao::value(std::string_view)),
             (required_sensitive, every, guatiao::map()),
             (required, pin, std::string()),
             (optional_sensitive, hint, std::string()),
             (required, label, std::string()),
             (required, touch, void(guatiao::map_ref)),
             (required, keep, void(guatiao::value)));
