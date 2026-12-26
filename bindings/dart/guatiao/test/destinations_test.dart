// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// A stored secret does not follow a changed destination: the shared
/// vectors every language runs, and what a refusal says.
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
                'destinations.json',
              ]),
            )
            as Map<String, Object?>;
    cases = (doc['cases']! as List).cast<Map<String, Object?>>();
  });

  List<Bound> bounds(Object? list) => [
    for (final item in (list! as List).cast<Map<String, Object?>>())
      Bound(item['key']! as String, item['by'] as String?),
  ];

  List<Bound> changed(Map<String, Object?> c) => destinationsChanged(
    c['schema'],
    c['submitted'],
    c['stored'],
    placeholder: c['placeholder']! as String,
  );

  Value back(Map<String, Object?> c) => unredact(
    c['schema'],
    c['submitted'],
    c['stored'],
    placeholder: c['placeholder']! as String,
  );

  /// What `unredact` refuses [c] with, or `null`.
  SecretsRefused? refusal(Map<String, Object?> c) {
    try {
      back(c).close();
      return null;
    } on SecretsRefused catch (e) {
      return e;
    }
  }

  test('every vector gives its list and its value', () {
    expect(cases, isNotEmpty);
    for (final c in cases) {
      final name = c['name']! as String;
      expect(changed(c), bounds(c['changed']), reason: name);
      if (c.containsKey('refused')) {
        expect(refusal(c)?.refused, bounds(c['refused']), reason: name);
      } else {
        final value = back(c);
        try {
          expect(value.toDart(), c['value'], reason: name);
        } finally {
          value.close();
        }
      }
    }
  });

  test('no refusal shows a secret', () {
    var seen = 0;
    for (final c in cases.where((c) => c.containsKey('refused'))) {
      final e = refusal(c)!;
      // Every secret of the file starts so.
      expect(
        '$e ${e.message} ${e.refused} ${changed(c)}',
        isNot(contains('s3cret')),
        reason: '${c['name']}',
      );
      for (final bound in e.refused) {
        expect(e.message, contains(bound.key));
      }
      seen += 1;
    }
    expect(seen, greaterThan(0));
  });

  test('a refusal is a BadValue that names each secret', () {
    final e = SecretsRefused(const [
      Bound('server.password', 'server.host'),
      Bound('token'),
    ]);
    expect(e, isA<BadValue>());
    expect(e.status, Status.badValue);
    expect(
      e.message,
      "these secrets have to be typed again: 'server.password' ('server.host' "
      "changed), 'token' (nothing is stored for it)",
    );
  });

  test('another failure is no refusal', () {
    // Nested past the walk's bound, a position the schema does describe.
    Object? deep = 'x';
    Object? schema = {'type': 'string'};
    for (var i = 0; i < 200; i++) {
      deep = [deep];
      schema = {'type': 'array', 'items': schema};
    }
    expect(
      () => unredact(schema, deep, deep),
      throwsA(allOf(isA<BadValue>(), isNot(isA<SecretsRefused>()))),
    );
    expect(() => unredact(5, {}, {}), throwsA(isA<WrongKind>()));
    expect(() => destinationsChanged(5, {}, {}), throwsA(isA<WrongKind>()));
  });
}
