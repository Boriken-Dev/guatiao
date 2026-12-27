// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// `dart run guatiao_intake:web [-o PATH] [--crate DIR] [--source DIR]
/// [--offline]`, in an application's folder, builds the WebAssembly module
/// its page loads (`loadModule`) and writes it as
/// `web/guatiao_intake.wasm`: values, schemas and forms in one file.
///
/// `-o` names another file, or a folder that is there. `--crate` builds the
/// application's own crate instead, for a module with more surfaces.
/// `--source` builds from a guatiao checkout, and `--offline` has cargo
/// fetch nothing.
///
/// It needs Rust and its `wasm32-unknown-unknown` target, and exits 1 with
/// one sentence where either is missing or the build fails.
library;

import 'dart:io';
import 'dart:isolate';

import 'package:guatiao_intake/src/web_module.dart';

Future<void> main(List<String> arguments) async {
  final library = await Isolate.resolvePackageUri(
    Uri.parse('package:guatiao_intake/guatiao_intake.dart'),
  );
  exitCode = await webModule(
    arguments,
    packageRoot: library!.resolve('../'),
    app: Directory.current,
  );
}
