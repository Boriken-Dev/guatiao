// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Reads the package's own source, which only the VM can.
@TestOn('vm')
library;

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

/// A string literal in Dart source: its text outside what it interpolates,
/// whether it is raw, and where it starts.
typedef Literal = ({String text, bool raw, int at});

/// The string literals of [source], interpolations read through (a string
/// in one is a literal of its own), comments left out.
List<Literal> literals(String source) {
  final out = <Literal>[];
  var at = 0;
  // Code and strings read each other: a string interpolates code.
  late final void Function({required bool raw}) string;

  // Reads code from [at] until an unmatched `}` (inside an interpolation)
  // or the end.
  void code({required bool nested}) {
    var depth = 0;
    while (at < source.length) {
      final c = source[at];
      if (source.startsWith('//', at)) {
        final end = source.indexOf('\n', at);
        at = end < 0 ? source.length : end;
      } else if (source.startsWith('/*', at)) {
        final end = source.indexOf('*/', at + 2);
        at = end < 0 ? source.length : end + 2;
      } else if (c == "'" || c == '"') {
        final raw =
            at > 0 &&
            source[at - 1] == 'r' &&
            (at < 2 || !RegExp('[A-Za-z0-9_]').hasMatch(source[at - 2]));
        string(raw: raw);
      } else if (c == '{') {
        depth += 1;
        at += 1;
      } else if (c == '}') {
        if (nested && depth == 0) return;
        depth -= 1;
        at += 1;
      } else {
        at += 1;
      }
    }
  }

  string = ({required bool raw}) {
    final start = at;
    final quote = source[at];
    final triple = source.startsWith(quote * 3, at);
    final close = triple ? quote * 3 : quote;
    at += close.length;
    final text = StringBuffer();
    while (at < source.length && !source.startsWith(close, at)) {
      final c = source[at];
      if (!raw && c == r'\') {
        final unicode = RegExp(r'u(\{[0-9A-Fa-f]+\}|[0-9A-Fa-f]{4})');
        at = unicode.matchAsPrefix(source, at + 1)?.end ?? at + 2;
      } else if (!raw && source.startsWith(r'${', at)) {
        at += 2;
        code(nested: true);
        at += 1;
      } else if (!raw && c == r'$') {
        at += 1;
        while (at < source.length &&
            RegExp('[A-Za-z0-9_]').hasMatch(source[at])) {
          at += 1;
        }
      } else {
        text.write(c);
        at += 1;
      }
    }
    at += close.length;
    out.add((text: text.toString(), raw: raw, at: start));
  };

  code(nested: false);
  return out;
}

/// The quoted texts in [source] that read as words for a person: a text
/// with a space or a capital at its start, once what it interpolates is
/// taken out. A key, a schema keyword, a raw string (a regular expression),
/// what a `RegExp` is built from, the message of what is thrown or reported
/// to `FlutterError`, what a `toString` answers and the name of a platform's
/// method are not.
List<String> shownTexts(String source) {
  final found = <String>[];
  for (final (:text, :raw, :at) in literals(source)) {
    if (raw || !RegExp('[A-Za-z]').hasMatch(text)) continue;
    if (RegExp(r'^[a-z_\-][A-Za-z0-9_\-./\[\]:#]*$').hasMatch(text)) continue;
    final before = source.substring(0, at);
    final statement = before.substring(
      [
            before.lastIndexOf(';'),
            before.lastIndexOf('{'),
            before.lastIndexOf('}'),
          ].reduce((a, b) => a > b ? a : b) +
          1,
    );
    if (statement.contains('throw ') ||
        statement.contains('toString()') ||
        statement.contains('.invokeMethod<') ||
        statement.trimRight().endsWith('RegExp(') ||
        statement.trimRight().endsWith('ErrorDescription(')) {
      continue;
    }
    found.add(text);
  }
  return found;
}

void main() {
  test('no text shown to a person is written outside words.dart', () {
    final folder = Directory('lib/src/form');
    final files = folder
        .listSync()
        .whereType<File>()
        .where((file) => file.path.endsWith('.dart'))
        .toList();
    expect(
      files.map((file) => file.uri.pathSegments.last),
      contains('words.dart'),
    );
    final stray = <String>[];
    for (final file in files) {
      final name = file.uri.pathSegments.last;
      if (name == 'words.dart') continue;
      for (final text in shownTexts(file.readAsStringSync())) {
        stray.add('$name: $text');
      }
    }
    expect(stray, isEmpty);
  });

  test('the scan finds a text written in place', () {
    expect(
      shownTexts('''
        Text('Add'),
        const _mask = '\\u2022\\u2022';
        tooltip: 'Remove \$title',
        label: Text('Add to \${schema.title}: name'),
        Key('form-field-\$path'),
        node['additionalProperties'],
        throw StateError('the model is closed');
        RegExp('(^|[^A-Za-z])'),
        context: ErrorDescription('while reading'),
        // Text('In a comment'),
      '''),
      ['Add', 'Remove ', 'Add to : name'],
    );
  });

  test('words.dart is where the English is', () {
    final words = File('lib/src/form/words.dart').readAsStringSync();
    expect(shownTexts(words), contains('More settings'));
  });
}
