// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What an add answers, and what a view tells of it.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

const _text = {'type': 'string'};

final _oneOrMany = {
  'anyOf': [
    _text,
    {'type': 'array', 'items': _text},
  ],
};

void main() {
  setUpAll(setUpGuatiao);

  test('addToList answers the path of what it added', () {
    final model = FormModel(
      schema: obj({
        'tags': {'type': 'array', 'items': _text},
        'nested': obj({
          'tags': {'type': 'array', 'items': _text},
        }),
        'one': _oneOrMany,
      }),
    );
    addTearDown(model.close);
    expect(model.addToList('tags', 'a'), 'tags[0]');
    expect(model.addToList('tags', 'b'), 'tags[1]');
    expect(model.addToList('nested.tags', 'a'), 'nested.tags[0]');
    // One entry is the value itself.
    expect(model.addToList('one', 'a'), 'one');
    expect(model.read('one'), 'a');
    expect(model.addToList('one', 'b'), 'one[1]');
    expect(model.addToList('one', 'c'), 'one[2]');
    expect(model.read('one[2]'), 'c');
  });
}
