// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Between the model and the view alone: the library file exports none of it.

/// An add box registers its operations while mounted. Only the box holds
/// the text, including when it is refused.
class PendingFormEntry {
  PendingFormEntry(this.path, {required this.commit, required this.discard});

  String path;
  final String? Function() commit;
  final void Function() discard;
}
