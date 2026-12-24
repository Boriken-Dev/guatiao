// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A part whose members stand next to its field, in the object holding it.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao/guatiao.dart' as guatiao;
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _secretA = 'secret-of-a';
const _secretB = 'secret-of-b';

Map<String, Object?> record() => obj({
  'on': {'type': 'boolean', 'default': true},
  'provider': {
    'type': 'string',
    'enum': ['a', 'b', 'clash'],
  },
  'settings': {
    'type': 'object',
    'title': 'Settings',
    'format': 'flat-settings-of:provider',
  },
});

Map<String, Object?> recordForm() => {
  'fields': {
    'settings': {
      'visibleWhen': {'field': 'on', 'equals': true},
    },
  },
};

Map<String, Object?> schemaA() => obj({
  'url': {'type': 'string', 'title': 'Address'},
  'port': {'type': 'integer'},
  'token': {'type': 'string', 'x-sensitive': true},
})..['required'] = ['url'];

Map<String, Object?> formA() => {
  'fields': {
    'url': {'placeholder': 'https://'},
    'port': {
      'visibleWhen': {'field': 'url', 'equals': 'http://local'},
    },
  },
};

Map<String, Object?> schemaB() => obj({
  'region': {'type': 'string'},
  'token': {'type': 'string', 'x-sensitive': true},
});

FormPart? besideParts(
  FormFieldSlot field, {
  Iterable<String> heldA = const [],
}) {
  if (field.schema.format != 'flat-settings-of:provider') return null;
  return switch (field.holder?.asMap()['provider']?.toDart()) {
    'a' => FormPartReady(
      'a',
      schema: schemaA(),
      form: formA(),
      beside: true,
      held: heldA,
    ),
    'b' => FormPartReady('b', schema: schemaB(), beside: true),
    // A part declaring a key its holder declares too.
    'clash' => FormPartReady(
      'clash',
      schema: obj({
        'provider': {'type': 'string'},
      }),
      beside: true,
    ),
    _ => null,
  };
}

FormModel model(Object? value, {Iterable<String> heldA = const []}) {
  final m = FormModel(
    schema: record(),
    form: recordForm(),
    value: value,
    partFor: (field) => besideParts(field, heldA: heldA),
  );
  addTearDown(m.dispose);
  return m;
}

String boxText(WidgetTester tester, String path) =>
    tester.widget<EditableText>(textIn(path)).controller.text;

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('its members stand beside the field, which draws nothing', (
    tester,
  ) async {
    final m = await show(
      tester,
      record(),
      form: recordForm(),
      value: {'provider': 'a', 'url': 'http://a'},
      partFor: besideParts,
    );
    expect(field('url'), findsOneWidget);
    expect(field('token'), findsOneWidget);
    expect(find.text('Settings'), findsNothing);
    expect(boxText(tester, 'url'), 'http://a');
    expect(m.layout().expand((group) => group.fields), [
      'on',
      'provider',
      'settings',
      'url',
      'port',
      'token',
    ]);
    await tester.enterText(textIn('url'), 'http://b');
    expect(m.value(), {'provider': 'a', 'url': 'http://b'});
  });

  test(
    "keys the holder does not declare belong to the id stored with them",
    () {
      final stored = {
        'provider': 'a',
        'url': 'http://a',
        'token': _secretA,
        'extra': 1,
      };
      final m = model(stored);
      m.setValue('provider', 'b');
      expect(m.value(), {'provider': 'b'});
      m.setText('token', _secretB);
      m.setValue('provider', 'a');
      expect(m.value(), stored);
      m.setValue('provider', 'b');
      expect(m.value(), {'provider': 'b', 'token': _secretB});
    },
  );

  testWidgets('a secret beside never reaches the other id, both ways', (
    tester,
  ) async {
    final m = await show(
      tester,
      record(),
      form: recordForm(),
      value: {'provider': 'a', 'token': _secretA},
      partFor: besideParts,
    );
    await tester.enterText(textIn('token'), 'typed-for-a');
    m.setValue('provider', 'b');
    await tester.pump();
    expect(boxText(tester, 'token'), '');
    expect(m.keepSecret('token'), isFalse);
    expect(m.holds('token'), isFalse);
    await tester.enterText(textIn('token'), 'typed-for-b');
    m.setValue('provider', 'a');
    await tester.pump();
    expect(boxText(tester, 'token'), '');
    expect(m.keepSecret('token'), isTrue);
    expect(m.read('token'), _secretA);
    m.setValue('provider', 'b');
    expect(m.read('token'), 'typed-for-b');
    expect(m.keepSecret('token'), isFalse);
    expect('${m.value()}', isNot(contains(_secretA)));
  });

  test('a key the holder declares too is a StateError naming it', () {
    expect(
      () => model({'provider': 'clash'}),
      throwsA(
        isA<StateError>().having(
          (e) => e.message,
          'message',
          contains('provider'),
        ),
      ),
    );
    final m = model({'provider': 'a'});
    expect(
      () => m.setValue('provider', 'clash'),
      throwsA(
        isA<StateError>().having(
          (e) => e.message,
          'message',
          contains('provider'),
        ),
      ),
    );
  });

  test('every path beside works as anywhere else', () {
    final m = model({'provider': 'a', 'token': _secretA}, heldA: ['port']);
    expect(m.field('url')?.title, 'Address');
    expect(m.hints('', 'url').placeholder, 'https://');
    expect(m.isVisible('', 'port'), isFalse);
    m.setText('url', 'http://local');
    expect(m.isVisible('', 'port'), isTrue);
    expect(m.holdsSecret('', 'token', m.field('token')!), isTrue);
    expect(m.fieldNamedIn('port is bad'), 'port');
    expect(m.holds('port'), isTrue);
    expect(m.value, throwsStateError);
    expect(m.value(placeholder: '*'), {
      'provider': 'a',
      'url': 'http://local',
      'token': _secretA,
      'port': '*',
    });
    m.remove('url');
    expect(m.check().keys, ['url']);
    m.clearSecret('token');
    expect(m.read('token'), guatiao.absent);
    expect(m.keepSecret('token'), isTrue);
    expect(m.read('token'), _secretA);
  });

  test('a hidden field hides what stands beside it', () {
    final m = model({'on': true, 'provider': 'a'});
    expect(m.check().keys, ['url']);
    m.setValue('on', false);
    expect(m.isVisible('', 'url'), isFalse);
    expect(m.check(), isEmpty);
    m.setValue('on', true);
    expect(m.isVisible('', 'url'), isTrue);
  });

  test('a field hidden from the start is not asked for its part', () {
    final m = model({'on': false, 'provider': 'a'});
    expect(m.layout().expand((group) => group.fields), isNot(contains('url')));
    expect(m.check(), isEmpty);
    m.setValue('on', true);
    expect(m.check().keys, ['url']);
  });

  testWidgets('hidden, it is not drawn', (tester) async {
    await show(
      tester,
      record(),
      form: recordForm(),
      value: {'on': false, 'provider': 'a'},
      partFor: besideParts,
    );
    expect(field('url'), findsNothing);
  });
}
