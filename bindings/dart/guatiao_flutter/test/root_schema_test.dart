// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

const _text = {'type': 'string'};

void main() {
  setUpAll(setUpGuatiao);

  test('a schema that is a map, a variant or a list as a whole is refused', () {
    final schemas = <String, Map<String, Object?>>{
      'a map of texts': {'type': 'object', 'additionalProperties': _text},
      'a map of anything': {'type': 'object', 'additionalProperties': true},
      'a variant': {
        'type': 'object',
        'x-variant-tag': 'kind',
        'oneOf': [
          obj({
            'kind': {'const': 'a'},
            'n': _text,
          }),
        ],
      },
      'a list': {'type': 'array', 'items': _text},
    };
    for (final MapEntry(key: what, value: schema) in schemas.entries) {
      expect(
        () => FormModel(schema: schema),
        throwsA(
          isA<ArgumentError>()
              .having((e) => e.name, 'name', 'schema')
              .having((e) => '${e.message}', 'message', contains('in a field')),
        ),
        reason: what,
      );
    }
  });

  test('a record with no field of its own is accepted', () {
    for (final schema in <Map<String, Object?>>[
      {'type': 'object'},
      obj({}),
      {'type': 'object', 'additionalProperties': false},
      {...obj({}), 'additionalProperties': true},
    ]) {
      final model = FormModel(schema: schema);
      addTearDown(model.dispose);
      expect(model.value(), isEmpty, reason: '$schema');
    }
  });
}
