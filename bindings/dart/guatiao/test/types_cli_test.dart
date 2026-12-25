// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// `dart run guatiao:kind types`: writes the committed classes, `--check`
/// tells a stale file, and a schema it cannot type exits 1 naming where.
@TestOn('vm')
library;

import 'dart:io';

import 'package:test/test.dart';

import 'support.dart';

void main() {
  test('the command writes, checks and refuses', () async {
    final dir = Directory.systemTemp.createTempSync('guatiao_types_');
    addTearDown(() => dir.deleteSync(recursive: true));
    final fixtures = repoPath([
      'bindings',
      'dart',
      'guatiao',
      'test',
      'fixtures',
    ]);
    final schema = '$fixtures${Platform.pathSeparator}settings.schema.json';
    final out = '${dir.path}${Platform.pathSeparator}settings_types.dart';
    Future<ProcessResult> run(List<String> args) => Process.run(
      Platform.resolvedExecutable,
      ['run', 'guatiao:kind', 'types', ...args],
      workingDirectory: repoPath(['bindings', 'dart', 'guatiao']),
    );

    final wrote = await run([schema, '-o', out]);
    expect(wrote.exitCode, 0, reason: '${wrote.stderr}');
    expect(File(out).readAsStringSync(), contains('final class Settings {'));
    expect((await run([schema, '-o', out, '--check'])).exitCode, 0);

    File(out).writeAsStringSync('// stale\n');
    final stale = await run([schema, '-o', out, '--check']);
    expect(stale.exitCode, 1);
    expect('${stale.stderr}', contains('is not what it would write'));

    final bad = File('${dir.path}${Platform.pathSeparator}bad.json')
      ..writeAsStringSync('{"type":"object","properties":{"x":{"minimum":3}}}');
    final named = await run([bad.path, '-o', out, '--name', 'Bad']);
    expect(named.exitCode, 1);
    expect('${named.stderr}', contains('#/properties/x'));

    final unnamed = await run([bad.path, '-o', out]);
    expect(unnamed.exitCode, 1);
    expect('${unnamed.stderr}', contains('--name'));
  });
}
