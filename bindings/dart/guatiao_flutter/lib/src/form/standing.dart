// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// What stands in a form at a path, taken to tell later whether it changed.
library;

/// What stood at a path when it was taken.
abstract interface class Standing {}

/// What stands in a model now.
abstract interface class StandingNow {
  /// Whether anything stands at [path].
  bool has(String path);

  /// What stands at [path], to compare with later.
  Standing at(String path);

  /// Whether what stands at [path] is what [was] took there: the same value
  /// by value, and no secret written since.
  bool stands(Standing was, String path);
}
