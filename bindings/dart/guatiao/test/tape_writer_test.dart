// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// The tape writer's text: every string, in a value or as a key, is the
/// tag, a length and the bytes `utf8.encode` gives, whatever mix of ASCII
/// and other text it holds and wherever the length's own size changes.
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:guatiao/src/tape.dart' show dartToWire, wireToDartStrict;
import 'package:test/test.dart';

List<int> _count(int n) {
  final out = <int>[];
  while (n >= 0x80) {
    out.add((n & 0x7f) | 0x80);
    n >>= 7;
  }
  return out..add(n);
}

List<int> _text(String text) {
  final body = utf8.encode(text);
  return [..._count(body.length), ...body];
}

void main() {
  // Lengths in UTF-16 units and in bytes that meet at a count's size
  // boundary: 127 and 128 units, and text that is under 128 units and over
  // 128 bytes.
  final texts = <String, String>{
    'empty': '',
    'one unit': 'a',
    'ascii': 'plain text',
    '127 ascii': 'x' * 127,
    '128 ascii': 'x' * 128,
    '16384 ascii': 'x' * 16384,
    'a long ascii text': 'x' * (1 << 20),
    'two-byte only': 'é',
    'three-byte only': '€',
    'a pair only': '😀',
    'ascii then two-byte': 'abcé',
    'ascii then a pair': 'ab😀',
    'long ascii then one': '${'x' * 300}é',
    'a count that grows': '${'x' * 100}${'€' * 14}',
    'a count that grows twice': '${'x' * 8000}${'😀' * 4000}',
    'a count that stays': '${'x' * 130}${'€' * 4}',
    'every kind': 'aé€😀' * 70000,
    'a lone high surrogate': 'ab\ud800cd',
    'a lone low surrogate': 'ab\udc00',
    'a trailing high surrogate': 'abc\ud83d',
    'a leading U+FEFF': '﻿abc',
  };

  group('a string', () {
    for (final e in texts.entries) {
      test('${e.key} is written as utf8.encode writes it', () {
        final expected = [4, ..._text(e.value)];
        expect(dartToWire(e.value), expected);
        final data = dartToWire(<Object?>[e.value, 1, e.value]);
        expect(data.sublist(0, 2), [6, 3]);
        expect(data.sublist(2, 2 + expected.length), expected);
      });

      test('${e.key} is written as a key the same way', () {
        final data = dartToWire({e.value: true});
        expect(data, [7, 1, ..._text(e.value), 2, 1]);
      });
    }

    test('a lone surrogate is read back as U+FFFD', () {
      expect(wireToDartStrict(dartToWire('ab\ud800cd')), 'ab�cd');
    });

    test('text that is not ASCII reads back as it was', () {
      for (final e in texts.entries) {
        if (e.value.contains(RegExp('[\ud800-\udfff]')) &&
            !RegExp(
              r'^(?:[^\ud800-\udfff]|[\ud800-\udbff][\udc00-\udfff])*$',
            ).hasMatch(e.value)) {
          continue;
        }
        expect(wireToDartStrict(dartToWire(e.value)), e.value, reason: e.key);
      }
    });

    test('strings of every size in one document keep their order', () {
      final doc = <String, Object?>{
        for (var i = 0; i < 40; i++)
          'k${'é' * i}': ['x' * (i * 37), '€' * i, 'a${'😀' * i}'],
      };
      final data = dartToWire(doc);
      expect(wireToDartStrict(data), doc);
      expect(data, isA<Uint8List>());
    });
  });
}
