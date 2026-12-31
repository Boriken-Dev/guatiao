// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What a model says of a path and of itself.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

const _text = {'type': 'string'};

void main() {
  setUpAll(setUpGuatiao);

  test('fieldPath leaves out list positions and map keys', () {
    final model = FormModel(
      schema: obj({
        'agents': {
          'type': 'array',
          'items': obj({
            'env': {'type': 'object', 'additionalProperties': _text},
          }),
        },
        'a.b': obj({'c.d': _text}),
      }),
    );
    addTearDown(model.close);
    expect(model.fieldPath(''), '');
    expect(model.fieldPath('agents[1].env[PATH]'), 'agents.env');
    expect(model.fieldPath('agents[0].env["a b"]'), 'agents.env');
    // A member whose name is not bare is kept.
    expect(model.fieldPath('["a.b"]["c.d"]'), '[a.b][c.d]');
    expect(() => model.fieldPath('agents['), throwsFormatException);
  });

  test('isClosed says whether close was called', () {
    final model = FormModel(schema: obj({'a': _text}));
    expect(model.isClosed, isFalse);
    model.close();
    expect(model.isClosed, isTrue);
  });
}
