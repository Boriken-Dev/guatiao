// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Off the web, Flutter hears every copy and cut itself, and no button takes
/// the focus from a text field behind its back.
library;

import 'package:flutter/widgets.dart' show Offset;

/// Hears nothing; answers what stops it.
void Function() hearBrowserCopies(bool Function(bool cut) take) => () {};

/// Keeps nothing; answers what stops it.
void Function() keepBrowserFocus(int viewId, bool Function(Offset at) holds) =>
    () {};
