// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'dart:typed_data';

/// Why a file is shown to a registry's check
/// (`guatiao_checked`'s `role`).
enum Role {
  /// A library the registry maps.
  library(0),

  /// A source file.
  source(1),

  /// A library a file imports that the registry maps first on Windows,
  /// from a source file's `import_dirs` or the import search.
  import(2),

  /// One of a library's own files a source reads.
  file(3);

  const Role(this.code);

  /// The `GUATIAO_ROLE_*` value.
  final int code;
}

/// Where a verified file is mapped from (`guatiao_verify`'s `placement`).
enum Placement {
  /// The file itself, held so nothing replaces it.
  held(0),

  /// A copy of the checked bytes, kept in the directory the host names.
  copy(1);

  const Placement(this.code);

  /// The `GUATIAO_PLACEMENT_*` value.
  final int code;
}

/// What a host lets a verified load do without rather than refuse
/// (`guatiao_verify`'s `allow`); a load that did says so in its report's
/// `allowances`.
enum Allowance {
  /// A copy directory another user can write.
  sharedCopyDir(1),

  /// A file another handle has open for writing.
  unheld(2),

  /// A copy reopened by its path.
  copyByPath(4),

  /// A scanned file whose declaration changed inside the check.
  changedDeclaration(8);

  const Allowance(this.code);

  /// The `GUATIAO_VERIFY_ALLOW_*` bit.
  final int code;
}

/// What a check is shown: the file, exactly the bytes that will be mapped
/// or interpreted, and their SHA-256. Valid for the call.
class Checked {
  Checked(this.role, this.path, this.data, this.sha256);

  /// Why the file is shown.
  final Role role;

  /// The file, as the host named it.
  final String path;

  /// The file's bytes, a copy.
  final Uint8List data;

  /// The 32 bytes of the SHA-256 of [data].
  final Uint8List sha256;

  /// `"sha256:"` and the hex of [sha256], as a load report names it.
  String get digest =>
      'sha256:${[for (final b in sha256) b.toRadixString(16).padLeft(2, '0')].join()}';

  @override
  String toString() => 'Checked(${role.name}, $path, ${data.length} bytes)';
}

/// A host's check: returning accepts the file; throwing refuses it, and
/// nothing of a refused file is mapped or run. A thrown `GuatiaoException`
/// keeps its status, anything else is `CheckRefused` with its text. It runs
/// on the host's thread while the registry loads (a file a source reads on
/// its engine's own thread is refused, "own thread", before the check is
/// called), and a call it makes on that registry is answered `Busy`.
typedef Check = void Function(Checked file);
