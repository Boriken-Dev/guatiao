// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// `null` given for a value a slot borrows: a null value, and no value at
/// all where the slot is nullable.
@TestOn('vm')
library;

import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:guatiao/guatiao.dart';
import 'package:guatiao/src/kind_generator.dart';
import 'package:guatiao/src/kind_runtime.dart' show hold, release;
import 'package:test/test.dart';

import 'fixtures/keeper_kind.dart';
import 'support.dart';

final class Says implements Keeper {
  @override
  String keep(Ref value) => '${value.tag.name} ${value.toDart()}';

  @override
  String keepIf(Ref? value) => value == null ? 'nothing' : keep(value);
}

void main() {
  late KeeperRemote keeper;
  late int ctx;
  setUp(() {
    final says = Says();
    ctx = hold(says);
    keeper = Keeper.kind.remote(
      Keeper.kind.tableFor(says),
      Keeper.kind.tableSize,
      Pointer<Void>.fromAddress(ctx),
    );
  });
  tearDown(() => release(ctx));

  test('null is a null value where the slot takes a value', () {
    expect(keeper.keep(null), 'nullValue null');
    expect(keeper.keep(3), 'number 3');
    expect(keeper.keep(absent), startsWith('absent'));
  });

  test('null is no value where the slot is nullable', () {
    expect(keeper.keepIf(null), 'nothing');
    expect(keeper.keepIf(3), 'number 3');
    final none = Value.nullValue();
    addTearDown(none.close);
    expect(keeper.keepIf(none), 'nullValue null');
  });

  test('the generated file is what the description writes', () {
    final committed =
        jsonDecode(
              File(
                repoPath([
                  'bindings',
                  'dart',
                  'guatiao',
                  'test',
                  'fixtures',
                  'keeper.kinds.json',
                ]),
              ).readAsStringSync(),
            )
            as Map<String, Object?>;
    final generated = generateKinds(
      committed,
      source: 'keeper.kinds.json',
      command:
          'dart run guatiao:kind test/fixtures/keeper.kinds.json -o '
          'test/fixtures/keeper_kind.dart',
    );
    final scratch = Directory.systemTemp.createTempSync('keeper_kind');
    addTearDown(() => scratch.deleteSync(recursive: true));
    final written = File('${scratch.path}/keeper_kind.dart')
      ..writeAsStringSync(generated);
    final formatted = Process.runSync(Platform.resolvedExecutable, [
      'format',
      '--output=show',
      written.path,
    ]);
    expect(formatted.exitCode, 0, reason: '${formatted.stderr}');
    expect(
      (formatted.stdout as String).replaceAll('\r\n', '\n'),
      startsWith(
        File(
          repoPath([
            'bindings',
            'dart',
            'guatiao',
            'test',
            'fixtures',
            'keeper_kind.dart',
          ]),
        ).readAsStringSync(),
      ),
    );
  });
}
