// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// `dart run guatiao_intake:web`, with a cargo and a rustc that only say
/// what they were asked: no Rust and no network needed.
@TestOn('vm')
library;

import 'dart:io';

import 'package:guatiao/hook.dart';
import 'package:guatiao_intake/src/web_module.dart';
import 'package:test/test.dart';

/// Stands in for cargo and for rustc, by the name it is run as. cargo keeps
/// its arguments in `$FAKE/asked`, then writes a module and tells of it as
/// cargo does, or fails when `$FAKE/broken` is there.
const _tool = r'''
import 'dart:convert';
import 'dart:io';

void main(List<String> arguments) {
  final fake = Platform.environment['FAKE']!;
  if (Platform.resolvedExecutable.contains('rustc')) {
    print('$fake/sysroot');
    return;
  }
  File('$fake/asked').writeAsStringSync(arguments.join('\n'));
  File('$fake/manifest').writeAsStringSync(
    File('Cargo.toml').readAsStringSync(),
  );
  if (File('$fake/broken').existsSync()) {
    stderr.writeln('error: it does not compile');
    exitCode = 101;
    return;
  }
  final at = arguments.indexOf('--manifest-path');
  final name = at < 0 ? 'guatiao_intake' : 'myapp';
  final target = arguments[arguments.indexOf('--target-dir') + 1];
  final module = File('$target/$name.wasm')
    ..createSync(recursive: true)
    ..writeAsStringSync('the module');
  print(
    jsonEncode({
      'reason': 'compiler-artifact',
      'package_id': 'path+file:///x#$name@0.0.0',
      'manifest_path': at < 0 ? '/x/Cargo.toml' : arguments[at + 1],
      'target': {'name': name},
      'filenames': [module.path],
    }),
  );
}
''';

String _exe(String name) => Platform.isWindows ? '$name.exe' : name;

void main() {
  late Directory tools;
  late Directory app;
  late StringBuffer out;
  late StringBuffer err;

  setUpAll(() {
    tools = Directory.systemTemp.createTempSync('guatiao_web_tools');
    final source = File('${tools.path}/tool.dart')..writeAsStringSync(_tool);
    final compiled = Process.runSync(Platform.resolvedExecutable, <String>[
      'compile',
      'exe',
      source.path,
      '-o',
      '${tools.path}/${_exe('cargo')}',
    ]);
    expect(compiled.exitCode, 0, reason: '${compiled.stderr}');
    File(
      '${tools.path}/${_exe('cargo')}',
    ).copySync('${tools.path}/${_exe('rustc')}');
  });
  tearDownAll(() => tools.deleteSync(recursive: true));

  setUp(() {
    app = Directory.systemTemp.createTempSync('guatiao_web_app');
    Directory('${app.path}/web').createSync();
    Directory(
      '${app.path}/fake/sysroot/lib/rustlib/wasm32-unknown-unknown/lib',
    ).createSync(recursive: true);
    out = StringBuffer();
    err = StringBuffer();
  });
  tearDown(() => app.deleteSync(recursive: true));

  Future<int> run(List<String> arguments, {String? path}) => webModule(
    arguments,
    packageRoot: Directory.current.uri,
    app: app,
    environment: <String, String>{
      ...Platform.environment,
      'PATH': path ?? tools.path,
      'HOME': app.path,
      'USERPROFILE': app.path,
      'FAKE': '${app.path}/fake',
    },
    out: out,
    err: err,
  );
  String read(String path) => File('${app.path}/$path').readAsStringSync();
  bool there(String path) => File('${app.path}/$path').existsSync();

  test('the module is built for a page and put in web/', () async {
    expect(await run(const []), 0, reason: '$err');
    expect(read('web/guatiao_intake.wasm'), 'the module');
    expect('$out', contains('guatiao_intake.wasm'));
    final asked = read('fake/asked').split('\n');
    expect(asked, containsAllInOrder(['--release', '-p', 'guatiao-intake']));
    expect(asked, containsAllInOrder(['--target', 'wasm32-unknown-unknown']));
    expect(asked, isNot(contains('--offline')));
    // A schema's patterns are checked, as in the native library.
    expect(read('fake/manifest'), contains('features = ["regex"]'));
    expect(
      Directory('${app.path}/web').listSync(),
      hasLength(1),
      reason: 'nothing is left beside it',
    );
  });

  test('-o names a file or a folder, --offline reaches cargo', () async {
    expect(await run(['-o', 'public/forms.wasm', '--offline']), 0);
    expect(read('public/forms.wasm'), 'the module');
    expect(there('web/guatiao_intake.wasm'), isFalse);
    expect(read('fake/asked').split('\n'), contains('--offline'));
    expect(await run(['-o', 'public']), 0);
    expect(read('public/guatiao_intake.wasm'), 'the module');
  });

  test("--crate builds the application's own crate", () async {
    File('${app.path}/native/Cargo.toml')
      ..createSync(recursive: true)
      ..writeAsStringSync('[package]\nname = "myapp"\n');
    expect(await run(['--crate', 'native']), 0, reason: '$err');
    expect(read('web/myapp.wasm'), 'the module');
    expect(await run(['--crate', 'nowhere']), 1);
    expect('$err', contains('has no Cargo.toml'));
  });

  group('one sentence says what is missing, and nothing is written:', () {
    Future<void> fails(
      Object message, {
      List<String> arguments = const [],
      String? path,
    }) async {
      expect(await run(arguments, path: path), 1);
      expect('$err'.trim(), message);
      expect('$err'.trim().split('\n').first, isNot(contains('Exception')));
      expect(there('web/guatiao_intake.wasm'), isFalse);
    }

    test('Rust', () async {
      await fails(startsWith('cargo was not found on PATH'), path: '');
    });

    test("Rust's target", () async {
      Directory('${app.path}/fake/sysroot').deleteSync(recursive: true);
      await fails(missingTarget('wasm32-unknown-unknown'));
      expect(there('fake/asked'), isFalse, reason: 'cargo did not run');
    });

    test('the web folder', () async {
      Directory('${app.path}/web').deleteSync();
      await fails(startsWith('There is no web folder in '));
    });

    test('a checkout', () async {
      await fails(
        startsWith('The source guatiao was told to build from'),
        arguments: ['--source', 'fake'],
      );
    });

    test('a build that works', () async {
      File('${app.path}/fake/broken').createSync();
      await fails(
        allOf(contains('(exit 101)'), contains('error: it does not compile')),
      );
    });
  });

  test('an argument it does not take answers how it is used', () async {
    expect(await run(['--bogus']), 64);
    expect(await run(['-o']), 64);
    expect('$err', contains('usage: dart run guatiao_intake:web'));
    expect(there('fake/asked'), isFalse);
  });
}
