// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Where a value's secrets stand: the shared vectors every language runs,
/// and what the answer shows.
library;

import 'dart:convert';

import 'package:guatiao/guatiao.dart';
import 'package:test/test.dart';

import 'support.dart';

void main() {
  late final List<Map<String, Object?>> cases;
  setUpAll(() async {
    await setUpLibrary();
    final doc =
        jsonDecode(
              await readRepoText([
                'crates',
                'guatiao',
                'tests',
                'vectors',
                'secret_places.json',
              ]),
            )
            as Map<String, Object?>;
    cases = (doc['cases']! as List).cast<Map<String, Object?>>();
  });

  List<SecretPlace> places(Object? list) => [
    for (final item in (list! as List).cast<Map<String, Object?>>())
      SecretPlace(item['key']! as String, item['declared']! as bool),
  ];

  test('every vector gives its places and its redaction', () {
    expect(cases, isNotEmpty);
    for (final c in cases) {
      final name = c['name']! as String;
      final found = secretPlaces(c['schema'], c['value']);
      expect(found, places(c['places']), reason: name);
      final hidden = redact(
        c['schema'],
        c['value'],
        placeholder: c['placeholder']! as String,
      );
      try {
        expect(hidden.toDart(), c['redacted'], reason: name);
      } finally {
        hidden.close();
      }
      // No value is in the answer; every secret of the file starts so.
      expect('$found', isNot(contains('s3cret')), reason: name);
    }
    // ignore: avoid_print
    print('${cases.length} cases ran');
  });

  test('a place is a path and a flag', () {
    final schema = {
      'type': 'object',
      'properties': {
        'password': {'type': 'string', 'x-sensitive': true},
      },
    };
    final found = secretPlaces(schema, {'password': 's3cret-1', 'extra': 1});
    expect(found, const [
      SecretPlace('password', true),
      SecretPlace('extra', false),
    ]);
    expect(found[1].declared, isFalse);
  });

  test('a schema that is no map is refused', () {
    expect(() => secretPlaces(5, {}), throwsA(isA<WrongKind>()));
  });
}
