// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Points the suite at the repository's own build output when nothing
/// else does, the way `bindings/python/guatiao/tests/conftest.py` does.
library;

import 'dart:io';

import 'package:guatiao/guatiao.dart' as guatiao;

import 'remote_server.dart';

String? _libraryDir;

/// The directory of the libraries the suite loads: `GUATIAO_LIBRARY` when
/// it names one, the directory of the file it names (an application's own
/// library carrying every surface, the example libraries beside it), or
/// the workspace's `target/debug`.
String libraryDir() {
  final cached = _libraryDir;
  if (cached != null) return cached;
  final env = Platform.environment['GUATIAO_LIBRARY'];
  if (env != null && env.isNotEmpty) {
    return _libraryDir = Directory(env).existsSync()
        ? env
        : File(env).parent.path;
  }
  final found = _workspaceTargetDebug();
  guatiao.libraryDirectory = found;
  return _libraryDir = found;
}

/// The file `GUATIAO_LIBRARY` names when it names one: an application's
/// own library, serving every surface it carries. `null` for a directory.
String? namedLibraryFile() {
  final env = Platform.environment['GUATIAO_LIBRARY'];
  if (env == null || env.isEmpty || Directory(env).existsSync()) return null;
  return env;
}

/// The repository root, found by walking up from this package.
String repoRoot() => _walkUp(
  (dir) =>
      Directory('${dir.path}${Platform.pathSeparator}crates').existsSync() &&
      File('${dir.path}${Platform.pathSeparator}Cargo.toml').existsSync(),
);

String _workspaceTargetDebug() {
  final root = repoRoot();
  return [root, 'target', 'debug'].join(Platform.pathSeparator);
}

String _walkUp(bool Function(Directory) matches) {
  var dir = Directory.current.absolute;
  for (var i = 0; i < 6; i++) {
    if (matches(dir)) return dir.path;
    final parent = dir.parent;
    if (parent.path == dir.path) break;
    dir = parent;
  }
  throw StateError('no repository root above ${Directory.current.path}');
}

/// A fresh directory under the checkout's `target/tmp`, not the system temp:
/// verified loading refuses a copy directory another account can write to,
/// and the system temp may grant that.
Directory scratchDir(String prefix) {
  final root = Directory(repoPath(['target', 'tmp', 'dart-tests']))
    ..createSync(recursive: true);
  return root.createTempSync(prefix);
}

/// A path under the repository root, joined for this platform.
String repoPath(List<String> parts) =>
    [repoRoot(), ...parts].join(Platform.pathSeparator);

/// `true` under dart2js; never on the VM.
const bool jsNumbers = identical(1, 1.0);

/// The suite runs in a browser.
const bool onWeb = false;

/// Points the suite at its libraries; [libraryDir] does the work.
Future<void> setUpLibrary() async => libraryDir();

/// The repository's file at [parts], as text.
Future<String> readRepoText(List<String> parts) async =>
    File(repoPath(parts)).readAsStringSync();

/// guatiao-remote-server on loopback over WebSocket (`remote_server.dart`):
/// the URL it serves, and what stops it.
Future<(Uri, Future<void> Function())> remoteServer() async {
  final server = await startRemoteServer();
  return (server.url, server.stop);
}

/// The same at server TLS over `wss://`: its URL, the fingerprint the VM
/// pins, and what stops it.
Future<(Uri, String?, Future<void> Function())> serverTlsServer() async {
  final server = await startRemoteServer(listen: serverTlsArguments);
  return (server.url, server.fingerprint, server.stop);
}

/// The same over WebTransport at [security] (`server-tls`, `none`,
/// `mutual-tls`): its URL, the certificate hashes a page pins, and what
/// stops it.
Future<(Uri, List<String>, Future<void> Function())> webTransportServer(
  String security,
) async {
  final server = await startRemoteServer(
    listen: webTransportArguments(security),
  );
  return (server.url, server.hashes, server.stop);
}

/// The WebTransport server that sends every datagram back, at none: its
/// URL, the certificate hashes a page pins, and what stops it.
Future<(Uri, List<String>, Future<void> Function())>
datagramEchoServer() async {
  final server = await startDatagramEcho();
  return (server.url, server.hashes, server.stop);
}
