// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// What `dart run guatiao_intake:web` does.
library;

import 'dart:io';

import 'package:guatiao/hook.dart';

const _usage =
    'usage: dart run guatiao_intake:web [-o PATH] [--crate DIR] '
    '[--source DIR] [--offline]';

/// Builds the module for the application in [app] and writes it there;
/// answers the exit code: 0, 1 where something is missing or the build
/// fails, 64 for [arguments] it does not take.
///
/// [packageRoot] is this package's own folder. [environment] is where cargo
/// is looked for and what it runs with, the process's by default.
Future<int> webModule(
  List<String> arguments, {
  required Uri packageRoot,
  required Directory app,
  Map<String, String>? environment,
  StringSink? out,
  StringSink? err,
}) async {
  final say = out ?? stdout;
  final complain = err ?? stderr;
  final named = <String, String>{};
  var offline = false;
  for (var at = 0; at < arguments.length; at++) {
    switch (arguments[at]) {
      case '-h' || '--help':
        say.writeln(_usage);
        return 0;
      case '--offline':
        offline = true;
      case final name && ('-o' || '--crate' || '--source')
          when at + 1 < arguments.length:
        named[name] = arguments[++at];
      default:
        complain.writeln(_usage);
        return 64;
    }
  }
  // A path is from the application's folder.
  final base = Uri.directory(app.absolute.path);
  Uri? folder(String name) => switch (named[name]) {
    final path? => base.resolveUri(Uri.directory(path)),
    null => null,
  };
  try {
    final output = named['-o'];
    final path = base.resolveUri(Uri.file(output ?? 'web')).toFilePath();
    final isFolder = FileSystemEntity.isDirectorySync(path);
    if (!isFolder && output == null) {
      throw HookFailure(
        'There is no web folder in ${app.absolute.path}: run this in the '
        "application's folder, or name the file with -o.",
      );
    }
    final built = await buildWebModule(
      package: 'guatiao_intake',
      packageRoot: packageRoot,
      crate: 'guatiao-intake',
      features: const <String>['guatiao/regex'],
      workDirectory: Directory.fromUri(
        base.resolve('.dart_tool/guatiao_intake/web/'),
      ),
      source: folder('--source'),
      appCrate: folder('--crate'),
      offline: offline,
      environment: environment,
    );
    final module = File(
      isFolder
          ? '$path${Platform.pathSeparator}${built.uri.pathSegments.last}'
          : path,
    )..parent.createSync(recursive: true);
    // Renamed into place, so that no page is served half a module.
    built.copySync('${module.path}.tmp').renameSync(module.path);
    final size = (module.lengthSync() / 1024).round();
    say.writeln('Wrote ${module.path} ($size KiB).');
    return 0;
  } on HookFailure catch (failure) {
    complain.writeln(failure.message);
    return 1;
  } on FileSystemException catch (failure) {
    complain.writeln('The module was not written: $failure');
    return 1;
  }
}
