// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A part of a form whose schema depends on another field: drawn under a
// field of its own, its values kept by place and id.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao/guatiao.dart' as guatiao;
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _secretA = 'secret-of-a';
const _secretB = 'secret-of-b';

/// A record naming a provider in one field and holding its settings in
/// another.
Map<String, Object?> record() => obj({
  'provider': {
    'type': 'string',
    'enum': ['a', 'b', 'c'],
  },
  'settings': {
    'type': 'object',
    'title': 'Settings',
    'format': 'settings-of:provider',
  },
});

/// Provider `a`'s settings: an address, a port and a token.
Map<String, Object?> schemaA() => obj({
  'url': {
    'type': 'string',
    'title': 'Address',
    'minLength': 3,
    'x-section': 'where',
  },
  'port': {'type': 'integer'},
  'token': {'type': 'string', 'x-sensitive': true},
})..['required'] = ['url'];

/// Provider `b`'s settings: a region and a token of the same name as `a`'s.
Map<String, Object?> schemaB() => obj({
  'region': {'type': 'string'},
  'token': {'type': 'string', 'x-sensitive': true},
});

/// Answers the settings of whatever `provider` beside the field names,
/// counting the questions.
class Providers {
  int asked = 0;
  Map<String, Object?>? formA;

  FormPart? call(FormFieldSlot field) {
    asked += 1;
    if (field.schema.format != 'settings-of:provider') return null;
    final chosen = field.holder?.asMap()['provider']?.toDart();
    return switch (chosen) {
      // A new map each time: the same id rebuilds nothing.
      'a' => FormPartReady('a', schema: schemaA(), form: formA),
      'b' => FormPartReady('b', schema: schemaB()),
      _ => null,
    };
  }
}

FormModel model(Providers providers, Object? value) {
  final m = FormModel(schema: record(), value: value, partFor: providers.call);
  addTearDown(m.dispose);
  return m;
}

String boxText(WidgetTester tester, String path) =>
    tester.widget<EditableText>(textIn(path)).controller.text;

void main() {
  setUpAll(setUpGuatiao);

  testWidgets("a ready part draws its schema's fields under the field", (
    tester,
  ) async {
    final providers = Providers();
    final m = await show(
      tester,
      record(),
      value: {
        'provider': 'a',
        'settings': {'url': 'http://a', 'port': 8},
      },
      partFor: providers.call,
    );
    expect(field('settings.url'), findsOneWidget);
    expect(field('settings.port'), findsOneWidget);
    expect(field('settings.region'), findsNothing);
    expect(find.text('Address (required)'), findsOneWidget);
    expect(boxText(tester, 'settings.url'), 'http://a');
    await tester.enterText(textIn('settings.port'), '9');
    expect(m.value(), {
      'provider': 'a',
      'settings': {'url': 'http://a', 'port': 9},
    });
  });

  test('a record held when the form opened belongs to the id chosen then', () {
    final m = model(Providers(), {
      'provider': 'a',
      'settings': {'url': 'http://a', 'token': _secretA},
    });
    m.setValue('provider', 'b');
    // Another id shows empty: nothing passes, not under the same name.
    expect(m.read('settings'), guatiao.absent);
    expect(m.holds('settings.token'), isFalse);
    expect(m.value(), {'provider': 'b'});
    m.setText('settings.region', 'north');
    m.setText('settings.token', _secretB);
    m.setValue('provider', 'a');
    expect(m.value(), {
      'provider': 'a',
      'settings': {'url': 'http://a', 'token': _secretA},
    });
    m.setValue('provider', 'b');
    // As the person left it earlier in this form.
    expect(m.value(), {
      'provider': 'b',
      'settings': {'region': 'north', 'token': _secretB},
    });
    expect('${m.value()}', isNot(contains(_secretA)));
  });

  test(
    'a field with no part answered again is ordinary, and holds its own',
    () {
      final m = model(Providers(), {
        'provider': 'a',
        'settings': {'url': 'http://a'},
      });
      m.remove('provider');
      expect(m.value(), <String, Object?>{});
      m.setValue('provider', 'a');
      expect(m.value(), {
        'provider': 'a',
        'settings': {'url': 'http://a'},
      });
    },
  );

  testWidgets('a secret typed for one id never reaches the other, both ways', (
    tester,
  ) async {
    final m = await show(
      tester,
      record(),
      value: {
        'provider': 'a',
        'settings': {'token': _secretA},
      },
      partFor: Providers().call,
    );
    await tester.enterText(textIn('settings.token'), 'typed-for-a');
    m.setValue('provider', 'b');
    await tester.pump();
    // A box of the same path is a new one: nothing typed for a is in it.
    expect(boxText(tester, 'settings.token'), '');
    expect(find.text(const FormWords().secretHeld), findsNothing);
    expect(m.keepSecret('settings.token'), isFalse);
    expect(m.isSecretCleared('settings.token'), isFalse);
    expect(m.value(), {'provider': 'b'});
    await tester.enterText(textIn('settings.token'), 'typed-for-b');
    m.setValue('provider', 'a');
    await tester.pump();
    expect(boxText(tester, 'settings.token'), '');
    expect(m.read('settings.token'), 'typed-for-a');
    // What a held before it was first changed is a's to put back.
    expect(m.keepSecret('settings.token'), isTrue);
    expect(m.read('settings.token'), _secretA);
    m.setValue('provider', 'b');
    expect(m.read('settings.token'), 'typed-for-b');
    expect(m.keepSecret('settings.token'), isFalse);
    expect(m.read('settings.token'), 'typed-for-b');
    expect('${m.value()}', isNot(contains('typed-for-a')));
    expect('${m.value()}', isNot(contains(_secretA)));
  });

  testWidgets(
    'an answer with the same id compiles nothing and keeps the control and its focus',
    (tester) async {
      final providers = Providers();
      final m = await show(
        tester,
        record(),
        value: {'provider': 'a'},
        partFor: providers.call,
      );
      expect(m.debugPartsCompiled, 1);
      await tester.tap(textIn('settings.url'));
      await tester.pump();
      final state = tester.state(textIn('settings.url'));
      final asked = providers.asked;
      for (final text in ['h', 'ht', 'htt', 'http']) {
        await tester.enterText(textIn('settings.url'), text);
        await tester.pump();
      }
      expect(providers.asked, greaterThan(asked));
      expect(m.debugPartsCompiled, 1);
      expect(tester.state(textIn('settings.url')), same(state));
      expect(
        tester.widget<EditableText>(textIn('settings.url')).focusNode.hasFocus,
        isTrue,
      );
      // Another id, then the first again: each compiled once.
      m.setValue('provider', 'b');
      m.setValue('provider', 'a');
      m.setValue('provider', 'b');
      expect(m.debugPartsCompiled, 2);
    },
  );

  test('every path inside a part works as anywhere else', () {
    final providers = Providers()
      ..formA = {
        'sections': [
          {'id': 'where', 'title': 'Where'},
        ],
        'fields': {
          'url': {'placeholder': 'https://'},
          'port': {
            'visibleWhen': {'field': 'url', 'equals': 'http://local'},
          },
        },
      };
    final m = model(providers, {
      'provider': 'a',
      'settings': {'url': 'http://a', 'token': _secretA},
    });
    expect(m.field('settings.url')?.title, 'Address');
    expect(m.field('settings')?.memberKeys, ['url', 'port', 'token']);
    expect(m.hints('settings', 'url').placeholder, 'https://');
    expect(m.layout('settings').map((group) => group.id), contains('where'));
    expect(m.isVisible('settings', 'port'), isFalse);
    m.setText('settings.url', 'http://local');
    expect(m.isVisible('settings', 'port'), isTrue);
    final token = m.field('settings.token')!;
    expect(m.holdsSecret('settings', 'token', token), isTrue);
    expect(m.holdsSecret('', 'settings', m.schema.member('settings')!), isTrue);
    expect(m.fieldNamedIn('bad value at settings.port'), 'settings.port');
    m.setText('settings.port', '12a');
    expect(m.issues.keys, ['settings.port']);
    expect(m.check().keys, ['settings.port']);
    m.setText('settings.port', '12');
    m.setText('settings.url', 'h');
    expect(m.check().keys, ['settings.url']);
    m.remove('settings.url');
    expect(m.check().keys, ['settings.url']);
    m.clearSecret('settings.token');
    expect(m.read('settings.token'), guatiao.absent);
    expect(m.keepSecret('settings.token'), isTrue);
    expect(m.read('settings.token'), _secretA);
    m.setText('settings.url', 'http://local');
    expect(m.check(), isEmpty);
  });

  test('shownValue and moveInList inside a part', () {
    final m = FormModel(
      schema: record(),
      value: {
        'provider': 'a',
        'settings': {
          'on': false,
          'note': 'hidden',
          'token': _secretA,
          'hosts': [
            {'name': 'one'},
            {'name': 'two'},
          ],
        },
      },
      partFor: (field) => field.path == 'settings'
          ? FormPartReady(
              'a',
              schema: obj({
                'on': {'type': 'boolean'},
                'note': {'type': 'string'},
                'token': {'type': 'string', 'x-sensitive': true},
                'hosts': {
                  'type': 'array',
                  'items': obj({
                    'name': {'type': 'string', 'minLength': 3},
                  }),
                },
              }),
              form: {
                'fields': {
                  for (final key in ['note', 'token'])
                    key: {
                      'visibleWhen': {'field': 'on', 'equals': true},
                    },
                },
              },
            )
          : null,
    );
    addTearDown(m.dispose);
    // A hidden field is left out; a hidden secret held and untouched stays.
    expect(m.shownValue(), {
      'provider': 'a',
      'settings': {
        'on': false,
        'token': _secretA,
        'hosts': [
          {'name': 'one'},
          {'name': 'two'},
        ],
      },
    });
    m.setText('settings.hosts[1].name', 'tw');
    expect(m.issues.keys, ['settings.hosts[1].name']);
    m.moveInList('settings.hosts', 1, 0);
    expect(m.read('settings.hosts'), [
      {'name': 'tw'},
      {'name': 'one'},
    ]);
    expect(m.issues.keys, ['settings.hosts[0].name']);
    expect(m.check().keys, ['settings.hosts[0].name']);
  });

  test('what is kept for an id not chosen lives in the wiping allocator', () {
    final m = model(Providers(), {
      'provider': 'a',
      'settings': {'token': _secretA},
    });
    final compiled = m.debugPartMemory;
    m.setValue('provider', 'b');
    final added = [
      for (final value in m.debugPartMemory)
        if (!compiled.any((other) => identical(other, value))) value,
    ];
    // b's schema and form, and a's value kept aside, in the wiping
    // allocator.
    expect(added.length, 3);
    expect(added.where((value) => value.isSensitive).length, 1);
  });

  test(
    'a ready part with nothing held yet has its required fields checked',
    () {
      final m = model(Providers(), {'provider': 'a'});
      expect(m.check().keys, ['settings.url']);
    },
  );

  test('a part is held in the wiping allocator from the start', () {
    final m = model(Providers(), {'provider': 'c'});
    expect(m.tree.isSensitive, isTrue);
  });

  test('everything a part holds in native memory is released at close', () {
    final m = FormModel(
      schema: record(),
      value: {
        'provider': 'a',
        'settings': {'token': _secretA},
      },
      partFor: Providers().call,
    );
    m.setValue('provider', 'b');
    m.setText('settings.token', _secretB);
    m.setValue('provider', 'a');
    final memory = m.debugPartMemory;
    // Both compiled parts, and what b holds while a is chosen.
    expect(memory.length, greaterThanOrEqualTo(5));
    expect(memory.every((value) => !value.isClosed), isTrue);
    m.close();
    expect(memory.every((value) => value.isClosed), isTrue);
  });

  test('a part whose form does not fit its schema is a StateError', () {
    expect(
      () => FormModel(
        schema: record(),
        value: {'provider': 'a'},
        partFor: (field) => field.path == 'settings'
            ? FormPartReady(
                'a',
                schema: schemaA(),
                form: {
                  'fields': {'nowhere': <String, Object?>{}},
                },
              )
            : null,
      ),
      throwsStateError,
    );
  });
}
