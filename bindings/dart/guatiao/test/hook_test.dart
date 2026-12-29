// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// `package:guatiao/hook.dart`: the target table, the switch that builds
/// nothing, the sentence each missing prerequisite fails with, and real
/// builds of the core and of an application's own crate for this machine.
@TestOn('vm')
library;

import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:code_assets/code_assets.dart';
import 'package:guatiao/hook.dart';
import 'package:hooks/hooks.dart';
import 'package:test/test.dart';

/// Runs the core package's hook in this process with [environment], and
/// answers its output with which of [symbols] its library exports: the
/// hook's directories are gone once it returns.
Future<(BuildOutput, Set<String>)> _run({
  List<String> symbols = const <String>[],
  Map<String, String>? environment,
  Map<String, Object?>? defines,
  OS? targetOS,
  Architecture? targetArchitecture,
  bool openLibrary = true,
}) async {
  late BuildOutput result;
  final exported = <String>{};
  await testCodeBuildHook(
    mainMethod: (arguments) => build(
      arguments,
      (input, output) => buildLibrary(
        input,
        output,
        crate: 'guatiao',
        features: const <String>['load'],
        environment: environment,
      ),
    ),
    check: (input, output) {
      result = output;
      final shared = _normPath(input.outputDirectoryShared.toFilePath());
      final outDir = _normPath(input.outputDirectory.toFilePath());
      for (final dep in output.dependencies) {
        final path = _normPath(dep.toFilePath());
        expect(
          _isInside(path, shared),
          isFalse,
          reason: 'hook output folder must not be watched: $path',
        );
        expect(
          _isInside(path, outDir),
          isFalse,
          reason: 'hook output folder must not be watched: $path',
        );
      }
      if (openLibrary) {
        for (final asset in output.assets.code) {
          final library = DynamicLibrary.open(asset.file!.toFilePath());
          exported.addAll(symbols.where(library.providesSymbol));
          library.close();
        }
      }
    },
    targetOS: targetOS,
    targetArchitecture: targetArchitecture,
    userDefines: defines == null
        ? null
        : PackageUserDefines(
            workspacePubspec: PackageUserDefinesSource(
              defines: defines,
              basePath: Directory.current.uri,
            ),
          ),
  );
  return (result, exported);
}

String _normPath(String path) {
  var resolved = File(path).absolute.path;
  if (FileSystemEntity.typeSync(resolved) != FileSystemEntityType.notFound) {
    try {
      resolved = File(resolved).resolveSymbolicLinksSync();
    } on FileSystemException {
      // Keep the absolute path when resolution fails.
    }
  }
  if (Platform.isWindows) {
    if (resolved.startsWith(r'\\?\')) resolved = resolved.substring(4);
    resolved = resolved.replaceAll('/', '\\').toLowerCase();
  }
  final sep = Platform.pathSeparator;
  while (resolved.length > 1 &&
      resolved.endsWith(sep) &&
      !(Platform.isWindows && resolved.length == 3 && resolved[1] == ':')) {
    resolved = resolved.substring(0, resolved.length - 1);
  }
  return resolved;
}

bool _isInside(String path, String dir) =>
    path == dir || path.startsWith('$dir${Platform.pathSeparator}');

Set<String> _depPaths(BuildOutput output) =>
    output.dependencies.map((uri) => _normPath(uri.toFilePath())).toSet();

/// Fake cargo/rustc tool compiled to an executable for testing
/// `locate-project` handling and config file watching without running rustc.
const String _fakeCargoSource = r'''
import 'dart:convert';
import 'dart:io';

void main(List<String> arguments) {
  final fake = Platform.environment['FAKE']!;
  if (Platform.resolvedExecutable.toLowerCase().contains('rustc')) {
    print('$fake${Platform.pathSeparator}sysroot');
    return;
  }
  if (arguments.isNotEmpty && arguments.first == 'locate-project') {
    final at = arguments.indexOf('--manifest-path');
    final manifest = at >= 0 && at + 1 < arguments.length
        ? arguments[at + 1]
        : '';
    File('$fake${Platform.pathSeparator}located.txt').writeAsStringSync(
      '$manifest\n',
      mode: FileMode.append,
    );
    final errorFile = File('$fake${Platform.pathSeparator}locate_error');
    if (errorFile.existsSync()) {
      stderr.writeln(errorFile.readAsStringSync().trim());
      exitCode = 101;
      return;
    }
    final map = jsonDecode(
      File('$fake${Platform.pathSeparator}locate_map.json').readAsStringSync(),
    ) as Map<String, Object?>;
    final key = manifest.replaceAll('\\', '/').toLowerCase();
    for (final entry in map.entries) {
      if (entry.key.replaceAll('\\', '/').toLowerCase() == key) {
        print(entry.value);
        return;
      }
    }
    stderr.writeln('unmapped manifest: $manifest');
    exitCode = 101;
    return;
  }
  final target = arguments[arguments.indexOf('--target-dir') + 1];
  final suffix = Platform.isWindows
      ? '.dll'
      : Platform.isMacOS
      ? '.dylib'
      : '.so';
  final lib = File('$target${Platform.pathSeparator}fake_lib$suffix')
    ..createSync(recursive: true)
    ..writeAsStringSync('stub');
  final artifacts = File('$fake${Platform.pathSeparator}artifacts.jsonl')
      .readAsLinesSync()
      .where((line) => line.trim().isNotEmpty);
  for (final line in artifacts) {
    print(line.replaceAll('__LIB__', jsonEncode(lib.path)));
  }
}
''';

String _exe(String name) => Platform.isWindows ? '$name.exe' : name;

Matcher _failsWith(String start) => throwsA(
  isA<HookFailure>().having((f) => f.message, 'message', startsWith(start)),
);

/// The directory holding cargo in this process's environment.
String _cargoDir() {
  final separator = Platform.isWindows ? ';' : ':';
  final exe = Platform.isWindows ? 'cargo.exe' : 'cargo';
  final home =
      Platform.environment['HOME'] ?? Platform.environment['USERPROFILE']!;
  for (final dir in <String>[
    ...(Platform.environment['PATH'] ?? '').split(separator),
    [home, '.cargo', 'bin'].join(Platform.pathSeparator),
  ]) {
    if (dir.isNotEmpty &&
        File('$dir${Platform.pathSeparator}$exe').existsSync()) {
      return dir;
    }
  }
  fail('no cargo on PATH or in ~/.cargo/bin');
}

String _metadata(BuildOutput output) => output.assets.encodedAssetsForBuild
    .where((asset) => asset.type == 'hooks/metadata')
    .map((asset) => '${asset.encoding['key']}=${asset.encoding['value']}')
    .join(',');

void main() {
  test('each Dart target has its Rust target', () {
    expect(rustTarget(OS.android, Architecture.arm64), 'aarch64-linux-android');
    expect(rustTarget(OS.android, Architecture.arm), 'armv7-linux-androideabi');
    expect(rustTarget(OS.android, Architecture.x64), 'x86_64-linux-android');
    expect(rustTarget(OS.linux, Architecture.x64), 'x86_64-unknown-linux-gnu');
    expect(
      rustTarget(OS.windows, Architecture.arm64),
      'aarch64-pc-windows-msvc',
    );
    expect(rustTarget(OS.macOS, Architecture.arm64), 'aarch64-apple-darwin');
    expect(rustTarget(OS.iOS, Architecture.arm64), 'aarch64-apple-ios');
    expect(
      rustTarget(OS.iOS, Architecture.arm64, iOSSdk: IOSSdk.iPhoneSimulator),
      'aarch64-apple-ios-sim',
    );
    // 32-bit x86 lays a 64-bit integer out on four bytes, which the ABI's
    // structs are not written for.
    expect(rustTarget(OS.android, Architecture.ia32), isNull);
  });

  test('build: false builds nothing and tells the packages over it', () async {
    final (output, _) = await _run(defines: <String, Object?>{'build': false});
    expect(output.assets.code, isEmpty);
    expect(_metadata(output), 'library=none');
  });

  group('a missing prerequisite is named in one sentence', () {
    late Directory empty;
    setUp(() => empty = Directory.systemTemp.createTempSync('guatiao_hook'));
    tearDown(() => empty.deleteSync(recursive: true));

    test('cargo', () async {
      await expectLater(
        _run(
          environment: <String, String>{
            'PATH': '',
            'HOME': empty.path,
            'USERPROFILE': empty.path,
          },
        ),
        _failsWith('cargo was not found on PATH or in ~/.cargo/bin'),
      );
    });

    test('the Android NDK', () async {
      await expectLater(
        _run(
          environment: <String, String>{
            'PATH': _cargoDir(),
            'HOME': empty.path,
            'USERPROFILE': empty.path,
          },
          targetOS: OS.android,
          targetArchitecture: Architecture.arm64,
        ),
        _failsWith('The Android NDK was not found'),
      );
    });

    test('Xcode', () async {
      await expectLater(
        _run(
          environment: <String, String>{
            'PATH': _cargoDir(),
            'HOME': empty.path,
            'USERPROFILE': empty.path,
          },
          targetOS: OS.iOS,
          targetArchitecture: Architecture.arm64,
        ),
        _failsWith('Xcode was not found'),
      );
    });

    test('the Rust target', () async {
      const triple = 'riscv64gc-unknown-linux-gnu';
      final sysroot = Process.runSync('rustc', <String>[
        '--print',
        'sysroot',
      ], runInShell: Platform.isWindows).stdout.toString().trim();
      final installed = Directory(
        [sysroot, 'lib', 'rustlib', triple].join(Platform.pathSeparator),
      ).existsSync();
      if (installed) {
        markTestSkipped('$triple is installed here');
        return;
      }
      await expectLater(
        _run(targetOS: OS.linux, targetArchitecture: Architecture.riscv64),
        throwsA(
          isA<HookFailure>().having(
            (f) => f.message,
            'message',
            missingTarget(triple),
          ),
        ),
      );
    });
  });

  test(
    'builds the core for this machine, with the sources it depends on',
    () async {
      final (output, exported) = await _run(
        symbols: const <String>['guatiao_value_free', 'guatiao_registry_new'],
      );
      expect(_metadata(output), 'library=guatiao');
      final asset = output.assets.code.single;
      expect(asset.id, 'package:guatiao/guatiao');
      expect(exported, {'guatiao_value_free', 'guatiao_registry_new'});
      expect(
        output.dependencies.map((uri) => uri.toFilePath()),
        contains(
          endsWith(
            ['crates', 'guatiao', 'src', 'lib.rs'].join(Platform.pathSeparator),
          ),
        ),
      );
      final rootManifest = Directory.current.uri
          .resolve('../../../Cargo.toml')
          .toFilePath();
      expect(_depPaths(output), contains(_normPath(rootManifest)));
    },
    timeout: const Timeout(Duration(minutes: 10)),
  );

  test(
    'a source that is no guatiao checkout is named in one sentence',
    () async {
      final empty = Directory.systemTemp.createTempSync('guatiao_no_source');
      addTearDown(() => empty.deleteSync(recursive: true));
      await expectLater(
        _run(defines: <String, Object?>{'source': empty.path}),
        _failsWith('The source guatiao was told to build from'),
      );
    },
  );

  test(
    'builds from the checkout the source define names, offline',
    () async {
      final checkout = Directory.current.uri
          .resolve('../../../')
          .toFilePath()
          .replaceAll('\\', '/');
      final (output, exported) = await _run(
        symbols: const <String>['guatiao_registry_new'],
        defines: <String, Object?>{'source': checkout, 'offline': true},
      );
      expect(_metadata(output), 'library=guatiao');
      expect(exported, {'guatiao_registry_new'});
      expect(
        output.dependencies.map((uri) => uri.toFilePath()),
        contains(
          endsWith(
            ['crates', 'guatiao', 'src', 'lib.rs'].join(Platform.pathSeparator),
          ),
        ),
      );
      final rootManifest = Directory.current.uri
          .resolve('../../../Cargo.toml')
          .toFilePath();
      expect(_depPaths(output), contains(_normPath(rootManifest)));
    },
    timeout: const Timeout(Duration(minutes: 10)),
  );

  test(
    'threads: true builds the core and the gate as one file',
    () async {
      final (output, exported) = await _run(
        symbols: const <String>[
          'guatiao_value_free',
          'guatiao_registry_new',
          'guatiao_gate_new',
          'guatiao_gate_wrap',
        ],
        defines: <String, Object?>{'threads': true},
      );
      expect(_metadata(output), 'library=guatiao');
      expect(output.assets.code.single.id, 'package:guatiao/guatiao');
      expect(exported, {
        'guatiao_value_free',
        'guatiao_registry_new',
        'guatiao_gate_new',
        'guatiao_gate_wrap',
      });
    },
    timeout: const Timeout(Duration(minutes: 20)),
  );

  test(
    "builds the application's own crate when told, one file for the surfaces",
    () async {
      final crate = Directory.systemTemp.createTempSync('guatiao_app_crate');
      addTearDown(() => crate.deleteSync(recursive: true));
      final core = Directory.current.uri
          .resolve('../../../crates/guatiao/')
          .toFilePath()
          .replaceAll('\\', '/');
      File('${crate.path}/Cargo.toml').writeAsStringSync('''
[package]
name = "hook_app"
version = "0.1.0"
edition = "2021"
publish = false

[lib]
crate-type = ["cdylib"]
path = "lib.rs"

[dependencies]
guatiao = { path = '$core' }

[workspace]
''');
      File('${crate.path}/lib.rs').writeAsStringSync('''
use guatiao as _;

#[no_mangle]
pub extern "C" fn hook_app_version() -> u32 {
    1
}
''');
      final (output, exported) = await _run(
        symbols: const <String>['hook_app_version', 'guatiao_value_free'],
        defines: <String, Object?>{'crate': crate.path},
      );
      expect(_metadata(output), 'library=app');
      final asset = output.assets.code.single;
      expect(asset.id, 'package:guatiao/guatiao');
      expect(exported, {'hook_app_version', 'guatiao_value_free'});
      final checkoutManifest = Directory.current.uri
          .resolve('../../../Cargo.toml')
          .toFilePath();
      expect(
        _depPaths(output),
        containsAll(<String>[
          _normPath('${crate.path}/Cargo.toml'),
          _normPath('${crate.path}/Cargo.lock'),
          _normPath(checkoutManifest),
        ]),
      );
    },
    timeout: const Timeout(Duration(minutes: 10)),
  );

  test('watches the workspace root manifest, lock file, path dep workspace '
      'and cargo config for a workspace member crate', () async {
    final root = Directory.systemTemp.createTempSync('guatiao_ws_hook');
    addTearDown(() => root.deleteSync(recursive: true));

    final otherWs = Directory('${root.path}/other_ws')..createSync();
    final dep = Directory('${otherWs.path}/dep')..createSync();
    File('${otherWs.path}/Cargo.toml').writeAsStringSync('''
[workspace]
members = ["dep"]
resolver = "2"
''');
    File('${otherWs.path}/Cargo.lock').writeAsStringSync('# unused lock\n');
    File('${dep.path}/Cargo.toml').writeAsStringSync('''
[package]
name = "hook_ws_dep"
version = "0.1.0"
edition = "2021"
publish = false

[lib]
path = "lib.rs"
''');
    File('${dep.path}/lib.rs').writeAsStringSync('pub fn val() -> u32 { 7 }\n');

    final ws = Directory('${root.path}/ws')..createSync();
    final member = Directory('${ws.path}/member')..createSync();
    Directory('${ws.path}/.cargo').createSync();
    File(
      '${ws.path}/.cargo/config.toml',
    ).writeAsStringSync('[term]\nverbose = false\n');
    final depPath = dep.path.replaceAll('\\', '/');
    File('${ws.path}/Cargo.toml').writeAsStringSync('''
[workspace]
members = ["member"]
resolver = "2"

[workspace.dependencies]
hook_ws_dep = { path = '$depPath' }
''');
    File('${member.path}/Cargo.toml').writeAsStringSync('''
[package]
name = "hook_ws_member"
version = "0.1.0"
edition = "2021"
publish = false

[lib]
crate-type = ["cdylib"]
path = "lib.rs"

[dependencies]
hook_ws_dep.workspace = true
''');
    File('${member.path}/lib.rs').writeAsStringSync('''
#[no_mangle]
pub extern "C" fn hook_ws_value() -> u32 {
    hook_ws_dep::val()
}
''');

    final (output, exported) = await _run(
      symbols: const <String>['hook_ws_value'],
      defines: <String, Object?>{'crate': member.path},
    );
    expect(exported, {'hook_ws_value'});
    final deps = _depPaths(output);
    expect(
      deps,
      containsAll(<String>[
        _normPath('${ws.path}/Cargo.toml'),
        _normPath('${ws.path}/Cargo.lock'),
        _normPath('${ws.path}/.cargo/config.toml'),
        _normPath('${member.path}/Cargo.toml'),
        _normPath('${otherWs.path}/Cargo.toml'),
        _normPath('${dep.path}/Cargo.toml'),
      ]),
    );
    expect(deps, isNot(contains(_normPath('${ws.path}/.cargo/config'))));
    expect(deps, isNot(contains(_normPath('${otherWs.path}/Cargo.lock'))));
    for (final uri in output.dependencies) {
      expect(
        uri.path.endsWith('/'),
        isFalse,
        reason: 'no directory expected in workspace dependencies: $uri',
      );
    }
  }, timeout: const Timeout(Duration(minutes: 10)));

  test('hooks_runner settles after a first-build Cargo.lock and rebuilds when '
      'only the workspace Cargo.toml changes', () async {
    final root = Directory.systemTemp.createTempSync('guatiao_runner_ws');
    addTearDown(() => root.deleteSync(recursive: true));

    final ws = Directory('${root.path}/ws')..createSync();
    final member = Directory('${ws.path}/member')..createSync();
    final wsManifest = File('${ws.path}/Cargo.toml')
      ..writeAsStringSync('''
[workspace]
members = ["member"]
resolver = "2"

[workspace.package]
version = "0.1.0"
''');
    File('${member.path}/Cargo.toml').writeAsStringSync('''
[package]
name = "hook_runner_member"
version.workspace = true
edition = "2021"
publish = false

[lib]
crate-type = ["cdylib"]
path = "lib.rs"
''');
    File('${member.path}/lib.rs').writeAsStringSync('''
#[no_mangle]
pub extern "C" fn hook_runner_minor() -> u32 {
    env!("CARGO_PKG_VERSION_MINOR").parse().unwrap()
}
''');

    final app = Directory('${root.path}/app')..createSync();
    Directory('${app.path}/bin').createSync();
    final guatiaoPath = Directory.current.path.replaceAll('\\', '/');
    File('${app.path}/pubspec.yaml').writeAsStringSync('''
name: hook_runner_probe
publish_to: none
environment:
  sdk: ^3.10.0
dependencies:
  guatiao:
    path: '$guatiaoPath'
hooks:
  user_defines:
    guatiao:
      crate: ../ws/member
''');
    File('${app.path}/bin/probe.dart').writeAsStringSync('''
import 'dart:ffi';

@Native<Uint32 Function()>(assetId: 'package:guatiao/guatiao')
external int hook_runner_minor();

void main() {
  print('minor=\${hook_runner_minor()}');
}
''');

    final dart = Platform.resolvedExecutable;
    final pubGet = Process.runSync(dart, const <String>[
      'pub',
      'get',
      '--offline',
    ], workingDirectory: app.path);
    expect(pubGet.exitCode, 0, reason: '${pubGet.stdout}\n${pubGet.stderr}');

    ProcessResult runProbe() => Process.runSync(dart, const <String>[
      'run',
      'bin/probe.dart',
    ], workingDirectory: app.path);

    final lockFile = File('${ws.path}/Cargo.lock');
    expect(lockFile.existsSync(), isFalse);

    // Build 1: cargo creates Cargo.lock during the build.
    final first = runProbe();
    expect(first.exitCode, 0, reason: '${first.stdout}\n${first.stderr}');
    expect('${first.stdout}'.trim(), endsWith('minor=1'));
    expect(lockFile.existsSync(), isTrue);

    final hookDir = Directory(
      '${app.path}/.dart_tool/hooks_runner/guatiao',
    ).listSync().whereType<Directory>().single;
    final hookStdout = File('${hookDir.path}/stdout.txt');
    expect(hookStdout.existsSync(), isTrue);

    // Build 2: at most one rerun after Cargo.lock was written on build 1.
    final second = runProbe();
    expect(second.exitCode, 0, reason: '${second.stdout}\n${second.stderr}');
    expect('${second.stdout}'.trim(), endsWith('minor=1'));

    // Build 3: hooks_runner skips the hook completely, leaving stdout.txt
    // untouched.
    const sentinel = 'sentinel-not-overwritten';
    hookStdout.writeAsStringSync(sentinel);
    final third = runProbe();
    expect(third.exitCode, 0, reason: '${third.stdout}\n${third.stderr}');
    expect('${third.stdout}'.trim(), endsWith('minor=1'));
    expect(
      hookStdout.readAsStringSync(),
      sentinel,
      reason: 'third build must run no hook work',
    );

    // Changing only the workspace Cargo.toml invalidates the cached hook
    // and rebuilds the library with the new version.
    wsManifest.writeAsStringSync('''
[workspace]
members = ["member"]
resolver = "2"

[workspace.package]
version = "0.2.0"
''');
    final fourth = runProbe();
    expect(fourth.exitCode, 0, reason: '${fourth.stdout}\n${fourth.stderr}');
    expect('${fourth.stdout}'.trim(), endsWith('minor=2'));
    expect(hookStdout.readAsStringSync(), isNot(sentinel));
  }, timeout: const Timeout(Duration(minutes: 10)));

  group('locate-project and config file discovery', () {
    late Directory tools;

    setUpAll(() {
      tools = Directory.systemTemp.createTempSync('guatiao_fake_cargo');
      final src = File('${tools.path}/tool.dart')
        ..writeAsStringSync(_fakeCargoSource);
      final compiled = Process.runSync(Platform.resolvedExecutable, <String>[
        'compile',
        'exe',
        src.path,
        '-o',
        '${tools.path}/${_exe('cargo')}',
      ]);
      expect(compiled.exitCode, 0, reason: '${compiled.stderr}');
      File(
        '${tools.path}/${_exe('cargo')}',
      ).copySync('${tools.path}/${_exe('rustc')}');
    });
    tearDownAll(() => tools.deleteSync(recursive: true));

    (Directory, Map<String, String>) makeFakeEnv() {
      final fake = Directory.systemTemp.createTempSync('guatiao_fake_env');
      addTearDown(() => fake.deleteSync(recursive: true));
      final triple = rustTarget(OS.current, Architecture.current)!;
      Directory(
        '${fake.path}/sysroot/lib/rustlib/$triple/lib',
      ).createSync(recursive: true);
      final env = <String, String>{
        ...Platform.environment,
        'PATH': tools.path,
        'HOME': fake.path,
        'USERPROFILE': fake.path,
        'FAKE': fake.path,
      };
      return (fake, env);
    }

    test('fails the hook with its words when locate-project fails', () async {
      final (fake, env) = makeFakeEnv();
      final crate = Directory('${fake.path}/crate')..createSync();
      final manifest = File('${crate.path}/Cargo.toml')
        ..writeAsStringSync('[package]\nname = "a"\n');
      File(
        '${fake.path}/locate_error',
      ).writeAsStringSync('error: broken workspace manifest\n');
      File('${fake.path}/artifacts.jsonl').writeAsStringSync(
        '${jsonEncode(<String, Object?>{
          'reason': 'compiler-artifact',
          'package_id': 'path+file:///a#a@0.1.0',
          'manifest_path': manifest.path,
          'target': <String, Object?>{'name': 'a'},
          'filenames': <Object?>['__LIB__'],
        }).replaceAll('"__LIB__"', '__LIB__')}\n',
      );

      await expectLater(
        _run(
          defines: <String, Object?>{'crate': crate.path},
          environment: env,
          openLibrary: false,
        ),
        throwsA(
          isA<HookFailure>().having(
            (f) => f.message,
            'message',
            allOf(
              contains('locate-project'),
              contains('broken workspace manifest'),
            ),
          ),
        ),
      );
    });

    test(
      'calls locate-project once per workspace root and watches only existing '
      'config and toolchain files',
      () async {
        final (fake, env) = makeFakeEnv();
        final ws = Directory('${fake.path}/ws')..createSync();
        final a = Directory('${ws.path}/a')..createSync();
        final b = Directory('${ws.path}/b')..createSync();
        final other = Directory('${fake.path}/other')..createSync();
        final c = Directory('${other.path}/c')..createSync();

        final wsManifest = File('${ws.path}/Cargo.toml')..createSync();
        final wsLock = File('${ws.path}/Cargo.lock')..createSync();
        final aManifest = File('${a.path}/Cargo.toml')..createSync();
        final bManifest = File('${b.path}/Cargo.toml')..createSync();
        final otherManifest = File('${other.path}/Cargo.toml')..createSync();
        final cManifest = File('${c.path}/Cargo.toml')..createSync();
        // A workspace of its own inside the first one.
        final vendored = Directory('${ws.path}/vendor/d')
          ..createSync(recursive: true);
        final vendorManifest = File('${ws.path}/vendor/Cargo.toml')
          ..createSync();
        final dManifest = File('${vendored.path}/Cargo.toml')..createSync();

        Directory('${ws.path}/.cargo').createSync();
        final cfgToml = File('${ws.path}/.cargo/config.toml')..createSync();
        final cfg = File('${ws.path}/.cargo/config')..createSync();
        final tcToml = File('${ws.path}/rust-toolchain.toml')..createSync();
        // A directory with a watched name must not be added.
        final dirNotFile = Directory('${a.path}/rust-toolchain')..createSync();
        final tcPlain = File('${fake.path}/rust-toolchain')..createSync();

        File('${fake.path}/locate_map.json').writeAsStringSync(
          jsonEncode(<String, String>{
            aManifest.path: wsManifest.path,
            bManifest.path: wsManifest.path,
            cManifest.path: otherManifest.path,
            dManifest.path: vendorManifest.path,
          }),
        );
        String artifact(String name, String manifestPath) =>
            jsonEncode(<String, Object?>{
              'reason': 'compiler-artifact',
              'package_id': 'path+file:///$name#$name@0.1.0',
              'manifest_path': manifestPath,
              'target': <String, Object?>{'name': name},
              'filenames': <Object?>['__LIB__'],
            }).replaceAll('"__LIB__"', '__LIB__');
        File('${fake.path}/artifacts.jsonl').writeAsStringSync(
          [
            artifact('a', aManifest.path),
            artifact('b', bManifest.path),
            artifact('c', cManifest.path),
            artifact('d', dManifest.path),
          ].join('\n'),
        );

        final (output, _) = await _run(
          defines: <String, Object?>{'crate': a.path},
          environment: env,
          openLibrary: false,
        );
        final deps = _depPaths(output);
        expect(
          deps,
          containsAll(<String>[
            _normPath(wsManifest.path),
            _normPath(wsLock.path),
            _normPath(aManifest.path),
            _normPath(bManifest.path),
            _normPath(otherManifest.path),
            _normPath(cManifest.path),
            _normPath(vendorManifest.path),
            _normPath(dManifest.path),
            _normPath(cfgToml.path),
            _normPath(cfg.path),
            _normPath(tcToml.path),
            _normPath(tcPlain.path),
          ]),
        );
        expect(deps, isNot(contains(_normPath(dirNotFile.path))));

        final located = File(
          '${fake.path}/located.txt',
        ).readAsLinesSync().where((line) => line.trim().isNotEmpty).toList();
        expect(located, hasLength(3));
        expect(
          located.map(_normPath),
          unorderedEquals(<String>[
            _normPath(aManifest.path),
            _normPath(cManifest.path),
            _normPath(dManifest.path),
          ]),
        );
      },
    );
  });

  test(
    "a crate that compiles C builds with Xcode's own cc first on PATH",
    () async {
      final crate = Directory.systemTemp.createTempSync('guatiao_c_crate');
      addTearDown(() => crate.deleteSync(recursive: true));
      File('${crate.path}/Cargo.toml').writeAsStringSync('''
[package]
name = "hook_c"
version = "0.1.0"
edition = "2021"
publish = false

[lib]
crate-type = ["cdylib"]
path = "lib.rs"

[workspace]
''');
      File('${crate.path}/lib.rs').writeAsStringSync('''
#[no_mangle]
pub extern "C" fn hook_c_version() -> u32 {
    1
}
''');
      File(
        '${crate.path}/system.c',
      ).writeAsStringSync('#include <TargetConditionals.h>\n');
      File('${crate.path}/build.rs').writeAsStringSync('''
fn main() {
    let status = std::process::Command::new("cc")
        .args(["-fsyntax-only", "system.c"])
        .status()
        .expect("cc runs");
    assert!(status.success(), "cc finds the system headers");
}
''');
      final clang = Process.runSync('/usr/bin/xcrun', <String>[
        '--find',
        'clang',
      ]).stdout.toString().trim();
      final (_, exported) = await _run(
        symbols: const <String>['hook_c_version'],
        defines: <String, Object?>{'crate': crate.path},
        environment: <String, String>{
          'PATH': <String>[
            File(clang).parent.path,
            _cargoDir(),
            '/usr/bin',
            '/bin',
          ].join(':'),
          'HOME': Platform.environment['HOME']!,
        },
      );
      expect(exported, {'hook_c_version'});
    },
    testOn: 'mac-os',
    timeout: const Timeout(Duration(minutes: 10)),
  );
}
