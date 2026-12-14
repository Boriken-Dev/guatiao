// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// A kind may have slots named `close` and `session_id`: the handle on an
/// object ends it with `destroy()`, and `close` is the kind's own slot.
@TestOn('vm')
library;

import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:guatiao/kinds.dart';
import 'package:guatiao/src/kind_generator.dart';
import 'package:guatiao/src/kind_runtime.dart' show hold;
import 'package:test/test.dart';

import 'fixtures/session_kind.dart';
import 'support.dart';

final class Talk implements Session, Disposable {
  static int disposed = 0;
  bool ended = false;

  @override
  String sessionId() => 'abc-1';

  @override
  void close() => ended = true;

  @override
  void dispose() => disposed++;
}

String fixture(String name) => File(
  repoPath(['bindings', 'dart', 'guatiao', 'test', 'fixtures', name]),
).readAsStringSync();

void main() {
  test('a slot named close is called, and destroy() ends the object', () {
    Talk.disposed = 0;
    final talk = Talk();
    final session = Session.kind.handle(
      Session.kind.tableFor(talk),
      Session.kind.tableSize,
      Pointer<Void>.fromAddress(hold(talk)),
    );
    expect(session.sessionId(), 'abc-1');
    session.close();
    expect(talk.ended, isTrue);
    expect(session.isDestroyed, isFalse, reason: 'close() is the kind\'s');
    expect(Talk.disposed, 0);
    session.destroy();
    expect(session.isDestroyed, isTrue);
    expect(Talk.disposed, 1);
    session.destroy();
    expect(Talk.disposed, 1, reason: 'destroyed once');
    expect(session.sessionId, throwsStateError);
  });

  test('the generated file is what the description writes', () {
    final generated = generateKinds(
      jsonDecode(fixture('session.kinds.json')) as Map<String, Object?>,
      source: 'session.kinds.json',
      command:
          'dart run guatiao:kind test/fixtures/session.kinds.json -o '
          'test/fixtures/session_kind.dart',
    );
    final scratch = Directory.systemTemp.createTempSync('session_kind');
    addTearDown(() => scratch.deleteSync(recursive: true));
    final written = File('${scratch.path}/session_kind.dart')
      ..writeAsStringSync(generated);
    final formatted = Process.runSync(Platform.resolvedExecutable, [
      'format',
      '--output=show',
      written.path,
    ]);
    expect(formatted.exitCode, 0, reason: '${formatted.stderr}');
    expect(
      (formatted.stdout as String).replaceAll('\r\n', '\n'),
      startsWith(fixture('session_kind.dart')),
    );
  });
}
