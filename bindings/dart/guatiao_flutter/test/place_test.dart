// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A field's place names it while its entry moves, and no other field.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

const _text = {'type': 'string'};

Map<String, Object?> _arm(String name) => obj({
  'kind': {'const': name},
  'token': _text,
});

void main() {
  setUpAll(setUpGuatiao);

  final schema = obj({
    'who': _text,
    'rows': {
      'type': 'array',
      'items': obj({'host': _text}),
    },
    'by': {
      'type': 'object',
      'additionalProperties': obj({'host': _text}),
    },
    'auth': {
      'x-variant-tag': 'kind',
      'oneOf': [_arm('a'), _arm('b')],
    },
    'ready': obj({}),
    'beside': _text,
  });

  FormModel model() {
    final model = FormModel(
      schema: schema,
      value: {
        'who': 'one',
        'rows': [
          {'host': 'a'},
          {'host': 'b'},
        ],
        'by': {
          'x': {'host': 'h'},
          'y': {'host': 'i'},
        },
        'auth': {'kind': 'a'},
      },
      partFor: (slot) => switch (slot.path) {
        'ready' => FormPartReady(
          '${slot.holder!.asMap()['who']!.toDart()}',
          schema: obj({'x': _text}),
        ),
        'beside' => FormPartReady(
          '${slot.holder!.asMap()['who']!.toDart()}',
          schema: obj({'extra': _text}),
          beside: true,
        ),
        _ => null,
      },
    );
    addTearDown(model.dispose);
    return model;
  }

  test('an entry keeps its place as others come and go', () {
    final m = model();
    final first = m.placeOf('rows[0].host');
    final second = m.placeOf('rows[1].host');
    expect(first, isNot(second));
    m.moveInList('rows', 1, 0);
    expect(m.placeOf('rows[0].host'), second);
    expect(m.placeOf('rows[1].host'), first);
    m.removeFromList('rows', 0);
    expect(m.placeOf('rows[0].host'), first);
    m.addToList('rows', {'host': 'c'});
    expect([first, second], isNot(contains(m.placeOf('rows[1].host'))));
    // The list written again holds other entries.
    m.setValue('rows', [
      {'host': 'd'},
      {'host': 'e'},
    ]);
    expect([first, second], isNot(contains(m.placeOf('rows[0].host'))));
    expect(m.placeOf('by[x].host'), isNot(m.placeOf('by[y].host')));
  });

  test('a field of another arm or part is another field', () {
    final m = model();
    final paths = ['auth.token', 'ready.x', 'extra'];
    final before = [for (final path in paths) m.placeOf(path)];
    final kept = m.placeOf('who');
    m.setText('who', 'two');
    m.chooseVariant('auth', m.field('auth')!, 'b');
    for (var i = 0; i < paths.length; i++) {
      expect(m.placeOf(paths[i]), isNot(before[i]), reason: paths[i]);
    }
    expect(m.placeOf('who'), kept);
  });

  test('every field listed has a place of its own and an owner', () {
    final m = model();
    final slots = m.fields();
    expect({for (final slot in slots) slot.place}.length, slots.length);
    for (final slot in slots) {
      expect(slot.ownerPath, ownerPath(slot.path));
      expect(slot.place, m.placeOf(slot.path));
    }
    expect(ownerPath('who'), '');
    expect(ownerPath('rows[1].host'), 'rows[1]');
    expect(ownerPath('by[x]'), 'by');
  });
}
