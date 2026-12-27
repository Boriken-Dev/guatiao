// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Off the web, Flutter hears every copy and cut itself.
library;

/// Hears nothing; answers what stops it.
void Function() hearBrowserCopies(bool Function(bool cut) take) => () {};
