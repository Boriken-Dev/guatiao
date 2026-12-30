// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A field behind a local `$ref` is the field its definition names.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

Map<String, Object?> _ref(String name) => {r'$ref': '#/\$defs/$name'};

void main() {
  setUpAll(setUpGuatiao);

  final schema = {
    r'$ref': '#/definitions/Root',
    'definitions': {
      'Root': obj({
        'port': {..._ref('Alias'), 'title': 'Listening port'},
        'group': _ref('Server'),
        'list': {'type': 'array', 'items': _ref('Server')},
        'map': {'type': 'object', 'additionalProperties': _ref('Server')},
        'auth': _ref('Auth'),
        'token': _ref('Token'),
      }),
    },
    r'$defs': {
      'Alias': _ref('Port'),
      'Port': {'type': 'integer', 'title': 'Port', 'minimum': 1},
      'Server': obj({'port': _ref('Port'), 'key': _ref('Token')}),
      'Token': {'type': 'string', 'x-sensitive': true},
      'Auth': {
        'x-variant-tag': 'kind',
        'oneOf': [
          obj({
            'kind': {'const': 'token'},
            'secret': _ref('Token'),
          }),
        ],
      },
    },
  };

  testWidgets('field() and the slot answer the schema the ref names', (
    tester,
  ) async {
    final slots = <String, FormFieldSlot>{};
    final m = await show(
      tester,
      schema,
      value: {
        'list': [<String, Object?>{}],
        'map': {'a': <String, Object?>{}},
        'auth': {'kind': 'token'},
        'token': 'sesame',
      },
      fieldBuilder: (context, slot, standard) {
        slots[slot.path] = slot;
        return standard;
      },
    );
    for (final path in [
      'port',
      'group.port',
      'group.key',
      'list[0].port',
      'list[0].key',
      'map[a].port',
      'auth.secret',
      'token',
    ]) {
      expect(slots, contains(path), reason: path);
      final slot = slots[path]!;
      expect(slot.schema.node, m.field(path)!.node, reason: path);
      expect(slot.sensitive, m.field(path)!.sensitive, reason: path);
    }
    expect(m.field('port')!.node, {
      'type': 'integer',
      'title': 'Listening port',
      'minimum': 1,
    });
    expect(m.field('group.key')!.sensitive, isTrue);
    expect(slots['auth.secret']!.sensitive, isTrue);
    expect(find.text('sesame'), findsNothing);
    expect(m.schema.member('group')!.hasMembers, isTrue);
  });

  testWidgets('a ref to nothing or back into itself stays as written', (
    tester,
  ) async {
    final m = await show(tester, {
      ...obj({
        'gone': _ref('Nothing'),
        'far': {r'$ref': 'other.json#/x'},
        'self': _ref('Loop'),
        'node': _ref('Node'),
      }),
      r'$defs': {
        'Loop': _ref('Loop'),
        'Node': obj({
          'name': {'type': 'string'},
          'child': _ref('Node'),
        }),
      },
    });
    expect(m.field('gone')!.node, _ref('Nothing'));
    expect(m.field('far')!.node, {r'$ref': 'other.json#/x'});
    expect(m.field('self')!.node, _ref('Loop'));
    expect(m.field('node.name')!.node, {'type': 'string'});
    expect(m.field('node.child')!.node, _ref('Node'));
  });

  test('definitions that double each other stop growing', () {
    final defs = <String, Object?>{
      'd0': obj({
        'a': {'type': 'string'},
      }),
      for (var i = 1; i < 40; i++)
        'd$i': obj({'a': _ref('d${i - 1}'), 'b': _ref('d${i - 1}')}),
    };
    final model = FormModel(
      schema: {
        ...obj({'top': _ref('d39')}),
        r'$defs': defs,
      },
    );
    addTearDown(model.dispose);
    expect(model.field('top.a')!.hasMembers, isTrue);
  });

  test('a provider configuration behind a ref has its form', () {
    final model = FormModel.forProvider(
      schema: {
        r'$ref': r'#/$defs/Config',
        r'$defs': {
          'Config': obj({'key': _ref('Key')}),
          'Key': {'type': 'string', 'x-sensitive': true},
        },
      },
    );
    addTearDown(model.dispose);
    expect(model.field('key')!.sensitive, isTrue);
    expect(model.holdsSecret('', 'key', model.field('key')!), isTrue);
  });
}
