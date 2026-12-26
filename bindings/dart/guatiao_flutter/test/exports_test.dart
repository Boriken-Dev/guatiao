// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Reads the package's own source, which only the VM can.
@TestOn('vm')
library;

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

/// The names of the public types [source] declares.
Set<String> publicTypes(String source) => {
  for (final found in RegExp(
    r'^(?:(?:abstract|base|final|interface|sealed) )*'
    r'(?:class|mixin|enum|typedef|extension type) ([A-Za-z]\w*)',
    multiLine: true,
  ).allMatches(source))
    found[1]!,
};

/// [file]'s text with that of its parts.
String withParts(File file) {
  final source = file.readAsStringSync();
  return [
    source,
    for (final part in RegExp(
      "^part '(.+)';",
      multiLine: true,
    ).allMatches(source))
      File('${file.parent.path}/${part[1]}').readAsStringSync(),
  ].join('\n');
}

void main() {
  test('every public type of the model and the view is one an app has', () {
    final library = File('lib/guatiao_flutter.dart').readAsStringSync();
    for (final name in ['form_model', 'form_view']) {
      final shown = RegExp("export 'src/form/$name.dart'\\s+show([^;]+);")
          .firstMatch(library)![1]!
          .split(',')
          .map((shown) => shown.trim())
          .toSet();
      final declared = publicTypes(withParts(File('lib/src/form/$name.dart')));
      expect(declared, isNotEmpty);
      expect(declared.difference(shown), isEmpty, reason: '$name.dart');
    }
  });
}
