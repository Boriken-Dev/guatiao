// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// `validate`'s refusal map against the shared vectors every
/// implementation reads: `key`, `expected`, and the `keyword` that refused
/// with its `limit`.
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
                'refusals.json',
              ]),
            )
            as Map<String, Object?>;
    cases = (doc['cases']! as List).cast<Map<String, Object?>>();
  });

  test('every vector is refused with its keyword and limit', () {
    expect(cases.length, greaterThanOrEqualTo(30));
    for (final c in cases) {
      final schema = Value.fromDart(c['schema']);
      final value = Value.fromDart(c['value']);
      try {
        final got = validate(schema, value);
        final want = c['refusal'];
        if (want == null) {
          expect(got, isNull, reason: '${c['name']}');
          continue;
        }
        expect(got, isNotNull, reason: '${c['name']}');
        expect(got!.remove('message'), isA<String>(), reason: '${c['name']}');
        expect(got, want, reason: '${c['name']}');
      } finally {
        schema.close();
        value.close();
      }
    }
  });
}
