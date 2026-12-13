// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// The flat store against the shared vectors every implementation reads
/// (`crates/guatiao-intake/tests/vectors/flat.json`).
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:guatiao/guatiao.dart';
import 'package:guatiao_intake/guatiao_intake.dart' as intake;
import 'package:test/test.dart';

import 'support.dart';

Uint8List _hex(String text) => Uint8List.fromList([
  for (var i = 0; i < text.length; i += 2)
    int.parse(text.substring(i, i + 2), radix: 16),
]);

/// The value a vector tree names.
Value _build(List<Object?> tree) {
  switch (tree[0] as String) {
    case 'absent':
      return Value.absent();
    case 'null':
      return Value.nullValue();
    case 'bool':
      return Value.boolean(tree[1] as bool);
    case 'number':
      return Value.number(tree[1] as String);
    case 'string':
      return Value.string(tree[1] as String);
    case 'bytes':
      return Value.bytes(_hex(tree[1] as String));
    case 'list':
      final value = Value.list();
      for (final item in tree[1] as List) {
        final child = _build(item as List<Object?>);
        value.asList().add(child);
        child.close();
      }
      return value;
    default:
      final value = Value.map();
      for (final pair in tree[1] as List) {
        final child = _build((pair as List)[1] as List<Object?>);
        value.asMap()[pair[0] as String] = child;
        child.close();
      }
      return value;
  }
}

Map<String, String> _store(Object? json) =>
    (json! as Map).cast<String, String>();

void main() {
  late final Map<String, Object?> doc;
  setUpAll(() async {
    await setUpLibrary();
    doc =
        jsonDecode(
              await readRepoText([
                'crates',
                'guatiao-intake',
                'tests',
                'vectors',
                'flat.json',
              ]),
            )
            as Map<String, Object?>;
  });

  List<Map<String, Object?>> list(String form) {
    final cases = (doc[form]! as List).cast<Map<String, Object?>>();
    expect(cases, isNotEmpty, reason: '$form holds no vector');
    return cases;
  }

  test('flatten writes the store and unflatten reads the tree back', () {
    for (final c in list('cases')) {
      final schema = Value.fromDart(c['schema']);
      final value = _build(c['tree']! as List<Object?>);
      try {
        final key = c['key']! as String;
        final reason = c['name']! as String;
        expect(
          intake.flatten(schema, key, value),
          _store(c['store']),
          reason: reason,
        );
        final back = intake.unflatten(schema, key, _store(c['store']));
        expect(back, isNotNull, reason: reason);
        expect(back!.toString(), value.toString(), reason: reason);
        back.close();
        expect(
          intake.validateTexts(schema, _store(c['store'])),
          isNull,
          reason: reason,
        );
      } finally {
        value.close();
        schema.close();
      }
    }
  });

  test('unflatten reads what a store holds', () {
    for (final c in list('reads')) {
      final schema = Value.fromDart(c['schema']);
      try {
        final reason = c['name']! as String;
        final back = intake.unflatten(
          schema,
          c['key']! as String,
          _store(c['store']),
        );
        if (c['tree'] == null) {
          expect(back, isNull, reason: reason);
          continue;
        }
        expect(back, isNotNull, reason: reason);
        final expected = _build(c['tree']! as List<Object?>);
        expect(back!.toString(), expected.toString(), reason: reason);
        back.close();
        expected.close();
      } finally {
        schema.close();
      }
    }
  });

  test('flatten refuses what has no spelling', () {
    for (final c in list('refused')) {
      final schema = Value.fromDart(c['schema']);
      final value = _build(c['tree']! as List<Object?>);
      try {
        expect(
          () => intake.flatten(schema, c['key']! as String, value),
          throwsA(isA<WrongKind>()),
          reason: c['name']! as String,
        );
      } finally {
        value.close();
        schema.close();
      }
    }
  });

  test('validateTexts names the entry it refuses', () {
    for (final c in list('texts')) {
      final schema = Value.fromDart(c['schema']);
      try {
        final reason = c['name']! as String;
        final answer = intake.validateTexts(schema, _store(c['store']));
        final error = c['error'] as Map?;
        if (error == null || !error.containsKey('key')) {
          expect(answer, isNull, reason: reason);
        } else {
          expect(answer, isNotNull, reason: reason);
          expect(answer!['key'], error['key'], reason: reason);
          expect(answer['message'], isA<String>(), reason: reason);
        }
      } finally {
        schema.close();
      }
    }
  });

  test('validateTexts takes a value and refuses what is not a text store', () {
    final schema = Value.fromDart({
      'type': 'object',
      'properties': {
        'port': {'type': 'integer'},
      },
    });
    final text = Value.fromDart({'port': '80'});
    final numbers = Value.fromDart({'port': 80});
    addTearDown(() {
      schema.close();
      text.close();
      numbers.close();
    });
    expect(intake.validateTexts(schema, text), isNull);
    expect(
      () => intake.validateTexts(schema, numbers),
      throwsA(isA<ArgumentError>()),
    );
    expect(
      () => intake.validateTexts(schema, {'port': 80}),
      throwsA(isA<ArgumentError>()),
    );
  });
}
