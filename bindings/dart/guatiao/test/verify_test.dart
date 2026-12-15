// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// A registry's verified loading through the binding's own callback: a
/// check over the exact bytes, refusing and accepting, and the race probe.
@TestOn('vm')
library;

import 'dart:io';
import 'dart:typed_data';

import 'package:crypto/crypto.dart' show sha256;
import 'package:guatiao/guatiao.dart';
import 'package:guatiao/src/verify.dart' show verifyStatesLive;
import 'package:test/test.dart';

import 'support.dart';

/// `source` (a file under the crate's C tests) built into `dir` as the
/// library `name` with each of `defines` passed as `-D<it>`; null without a
/// C compiler. Compiles with `CC` where it is set, else the first of clang
/// and cc found.
String? buildC(
  String source,
  Directory dir,
  String name, [
  List<String> defines = const [],
]) {
  final named = Platform.environment['CC'] ?? '';
  final compilers = named.isNotEmpty
      ? [named]
      : ['clang', r'C:\Program Files\LLVM\bin\clang.exe', 'cc'];
  final file = '${dir.path}/${dllFilename(name)}';
  for (final cc in compilers) {
    try {
      final result = Process.runSync(cc, [
        '-shared',
        '-std=c11',
        if (!Platform.isWindows) '-fPIC',
        for (final d in defines) '-D$d',
        '-I',
        repoPath(['crates', 'guatiao', 'include']),
        '-I',
        repoPath(['examples', 'greeter_kind', 'include']),
        '-o',
        file,
        repoPath(['crates', 'guatiao', 'tests', 'c_consumer', source]),
      ]);
      expect(result.exitCode, 0, reason: '${result.stderr}');
      return file;
    } on ProcessException {
      if (named.isNotEmpty) rethrow;
    }
  }
  return null;
}

String digestOf(File file) =>
    'sha256:${sha256.convert(file.readAsBytesSync())}';

/// The checked marker library and its replacement, each initialiser
/// appending its id to `marker`; `library` is a copy of the checked one.
({File library, File replacement, File marker})? markerPair() {
  final dir = Directory.systemTemp.createTempSync('guatiao-dart-verify-');
  final marker = File('${dir.path}/marker.txt');
  String? build(String id) => buildC('ctor_marker.c', dir, id, [
    'MARKER_FILE="${marker.path.replaceAll(r'\', '/')}"',
    'MARKER_ID="$id"',
  ]);
  final checked = build('verified_checked');
  final swapped = build('verified_swapped');
  if (checked == null || swapped == null) return null;
  final library = File(
    '${dir.path}/library${checked.substring(checked.lastIndexOf('.'))}',
  );
  File(checked).copySync(library.path);
  return (library: library, replacement: File(swapped), marker: marker);
}

List<String> ran(File marker) => marker.existsSync()
    ? marker
          .readAsStringSync()
          .split(RegExp(r'\s+'))
          .where((s) => s.isNotEmpty)
          .toList()
    : <String>[];

void main() {
  setUpAll(libraryDir);

  test('a refusing check over the C greeter loads nothing', () {
    final dir = Directory.systemTemp.createTempSync('guatiao-dart-verify-');
    final file = buildC('greeter_in_c.c', dir, 'c_greeter');
    if (file == null) {
      markTestSkipped('no C compiler found');
      return;
    }
    final seen = <Checked>[];
    final reg = Registry('dart-verify-refuse', '1.0');
    addTearDown(reg.close);
    reg.setVerify((c) {
      seen.add(c);
      throw StateError('c_greeter is not pinned');
    });
    final report = reg.loadFile(file);
    expect(report['failed'], contains('c_greeter is not pinned'));
    expect(report['digest'], digestOf(File(file)));
    expect(reg.libraries(), isEmpty);
    expect(seen.map((c) => c.role), [Role.library]);
    expect(seen.single.data, File(file).readAsBytesSync());
    expect(seen.single.digest, digestOf(File(file)));
    expect(seen.single.path, endsWith(dllFilename('c_greeter')));
  });

  test('an accepting check over the C greeter loads it and says so', () {
    final dir = Directory.systemTemp.createTempSync('guatiao-dart-verify-');
    final file = buildC('greeter_in_c.c', dir, 'c_greeter');
    if (file == null) {
      markTestSkipped('no C compiler found');
      return;
    }
    final reg = Registry('dart-verify-accept', '1.0');
    addTearDown(reg.close);
    reg.setVerify((_) {});
    final report = reg.loadFile(file);
    final verified = ((report['loaded']! as Map)['verified']! as Map)
        .cast<String, Object?>();
    expect(verified['digest'], digestOf(File(file)));
    expect(verified['allowances'], isEmpty);
    expect(reg.providers('greeter'), isNotEmpty);
  });

  test(
    'the race probe: the check replaces the file, the checked bytes map',
    () {
      final pair = markerPair();
      if (pair == null) {
        markTestSkipped('no C compiler found');
        return;
      }
      final checkedBytes = pair.library.readAsBytesSync();
      final replacement = pair.replacement.readAsBytesSync();
      final shown = <Uint8List>[];
      final reg = Registry('dart-verify-race', '1.0');
      addTearDown(reg.close);
      reg.setVerify(
        (c) {
          shown.add(c.data);
          // A copy is never held, so the swap succeeds on every platform.
          File(c.path).writeAsBytesSync(replacement);
        },
        placement: Placement.copy,
        dir: '${pair.library.parent.path}/copies',
      );
      final report = reg.loadFile(pair.library.path);
      final loaded = (report['loaded']! as Map).cast<String, Object?>();
      expect(loaded['id'], 'verified_checked');
      final verified = (loaded['verified']! as Map).cast<String, Object?>();
      expect(File(verified['copy']! as String).readAsBytesSync(), checkedBytes);
      expect(shown.single, checkedBytes);
      expect(pair.library.readAsBytesSync(), replacement);
      expect(ran(pair.marker), ['verified_checked']);
    },
  );

  test('the same swap with no check maps the replacement', () {
    final pair = markerPair();
    if (pair == null) {
      markTestSkipped('no C compiler found');
      return;
    }
    pair.library.writeAsBytesSync(pair.replacement.readAsBytesSync());
    final reg = Registry('dart-verify-control', '1.0');
    addTearDown(reg.close);
    final loaded = (reg.loadFile(pair.library.path)['loaded']! as Map)
        .cast<String, Object?>();
    expect(loaded['id'], 'verified_swapped');
    expect(loaded, isNot(contains('verified')));
    expect(ran(pair.marker), ['verified_swapped']);
  });

  test('a refused library never runs and an accepted one does', () {
    final pair = markerPair();
    if (pair == null) {
      markTestSkipped('no C compiler found');
      return;
    }
    final reg = Registry('dart-verify-marker', '1.0');
    addTearDown(reg.close);
    reg.setVerify((_) => throw const FormatException('bad bytes'));
    final report = reg.loadFile(pair.library.path);
    expect(report['failed'], contains('bad bytes'));
    expect(ran(pair.marker), isEmpty);
    reg.setVerify(
      (_) => throw BadValue(Status.badValue.code, 'its own status'),
    );
    expect(
      reg.loadFile(pair.library.path)['failed'],
      contains('its own status'),
    );
    expect(ran(pair.marker), isEmpty);
    reg.setVerify((_) {});
    expect(
      (reg.loadFile(pair.library.path)['loaded']! as Map)['id'],
      'verified_checked',
    );
    expect(ran(pair.marker), ['verified_checked']);
    reg.setVerify(null);
  });

  test('a setting the core cannot take is refused and changes nothing', () {
    final reg = Registry('dart-verify-bad', '1.0');
    addTearDown(reg.close);
    final before = verifyStatesLive();
    expect(
      () => reg.setVerify((_) {}, placement: Placement.copy),
      throwsA(isA<BadValue>()),
    );
    expect(verifyStatesLive(), before);
  });

  test(
    'replacing the setting and closing the registry free the callbacks',
    () async {
      final before = verifyStatesLive();
      final reg = Registry('dart-verify-release', '1.0');
      reg.setVerify((_) {});
      reg.setVerify((_) {});
      expect(verifyStatesLive() - before, 1);
      reg.close();
      expect(verifyStatesLive() - before, 0);
      await Future<void>.delayed(Duration.zero);
    },
  );

  test('the header names the placement, role and allowance codes', () {
    final header = File(
      repoPath(['crates', 'guatiao', 'include', 'guatiao.h']),
    ).readAsStringSync();
    final named = {
      for (final m in RegExp(
        r'#define GUATIAO_(VERIFY_ALLOW_[A-Z_]+|ROLE_[A-Z]+|PLACEMENT_[A-Z]+) (\d+)',
      ).allMatches(header))
        m[1]!: int.parse(m[2]!),
    };
    expect(
      named.entries
          .where((e) => e.key.startsWith('VERIFY_ALLOW_'))
          .map((e) => e.value)
          .toSet(),
      Allowance.values.map((w) => w.code).toSet(),
    );
    for (final r in Role.values) {
      expect(named['ROLE_${r.name.toUpperCase()}'], r.code);
    }
    for (final p in Placement.values) {
      expect(named['PLACEMENT_${p.name.toUpperCase()}'], p.code);
    }
  });

  final rhaiSource =
      Platform.environment['GUATIAO_RHAI_SOURCE'] ??
      repoPath([
        'crates',
        'guatiao-source-rhai',
        'target',
        'debug',
        dllFilename('guatiao_source_rhai'),
      ]);
  final rhaiBuilt = File(rhaiSource).existsSync();
  if (!rhaiBuilt) {
    print('verify_test: no guatiao-source-rhai build at $rhaiSource; skipped');
  }

  test('a library a source reads on its own thread is refused in words, '
      'and the check is never shown its script', () {
    final shown = <String>[];
    final reg = Registry('dart-verify-rhai', '1.0');
    addTearDown(reg.close);
    reg.setVerify((file) => shown.add(file.path.split(RegExp(r'[\\/]')).last));
    final config = {
      'dirs': [
        repoPath(['examples', 'rhai_provider']),
      ],
      'kinds': [
        repoPath([
          'examples',
          'greeter_kind',
          'include',
          'greeter_kind.kinds.json',
        ]),
      ],
    };
    var words = '';
    try {
      reg.addSourceFile(rhaiSource, config);
      final changed = reg.refresh();
      expect(changed['loaded'], isEmpty);
      words = '${changed['refused']}';
    } on GuatiaoException catch (e) {
      words = '$e';
    }
    expect(words, contains('own thread'));
    expect(shown, isNot(contains('rhai_greeter.rhai')));
    expect(reg.libraries(), isEmpty);
  }, skip: rhaiBuilt ? false : 'no guatiao-source-rhai build at $rhaiSource');
}
