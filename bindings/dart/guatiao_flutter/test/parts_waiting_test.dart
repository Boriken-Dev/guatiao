// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A part being asked for, one that cannot be had, and the app knowing
// more.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

Map<String, Object?> record() => obj({
  'name': {'type': 'string'},
  'provider': {'type': 'string'},
  'settings': {'type': 'object', 'format': 'settings-of:provider'},
  'flat': {'type': 'object', 'format': 'flat-settings-of:provider'},
});

Map<String, Object?> schemaA() => obj({
  'url': {'type': 'string', 'title': 'Address'},
});

const _stored = {
  'provider': 'a',
  'settings': {'url': 'http://a', 'kept': true},
};

/// What the app knows of each provider: a schema, `null` while it is being
/// asked for, or why it cannot be had.
class Catalog {
  final known = <String, Object?>{};

  FormPart? call(FormFieldSlot field) {
    if (field.schema.format != 'settings-of:provider') return null;
    final chosen = field.holder?.asMap()['provider']?.toDart();
    if (chosen is! String) return null;
    return switch (known[chosen]) {
      final Map<String, Object?> schema => FormPartReady(
        chosen,
        schema: schema,
      ),
      final String why => FormPartUnknown(chosen, why),
      _ => FormPartPending(chosen),
    };
  }
}

void main() {
  setUpAll(setUpGuatiao);

  const words = FormWords();

  testWidgets('a part being asked for takes no input, keeps what is stored, '
      'and keeps the form from being saved', (tester) async {
    final m = await show(
      tester,
      record(),
      value: _stored,
      partFor: Catalog().call,
    );
    expect(find.byKey(const Key('form-part-pending-settings')), findsOneWidget);
    expect(find.text(words.partPending), findsOneWidget);
    expect(field('settings.url'), findsNothing);
    expect(
      find.descendant(
        of: field('settings'),
        matching: find.byType(EditableText),
      ),
      findsNothing,
    );
    expect(m.value(), _stored);
    expect(m.check(), {'settings': words.partPending});
    await tester.enterText(textIn('name'), 'x');
    expect(m.value(), {..._stored, 'name': 'x'});
  });

  testWidgets(
    'a part that cannot be had says why and lets the record be saved',
    (tester) async {
      final catalog = Catalog()..known['a'] = 'No host reports a.';
      final m = await show(
        tester,
        record(),
        value: _stored,
        partFor: catalog.call,
      );
      expect(
        find.byKey(const Key('form-part-unknown-settings')),
        findsOneWidget,
      );
      expect(find.text('No host reports a.'), findsOneWidget);
      expect(field('settings.url'), findsNothing);
      expect(m.check(), isEmpty);
      expect(m.value(), _stored);
    },
  );

  testWidgets(
    'partsChanged asks again, and what is stored is shown in the part',
    (tester) async {
      final catalog = Catalog();
      final m = await show(
        tester,
        record(),
        value: _stored,
        partFor: catalog.call,
      );
      var heard = 0;
      m.addListener(() => heard += 1);
      catalog.known['a'] = schemaA();
      expect(field('settings.url'), findsNothing);
      m.partsChanged();
      expect(heard, 1);
      await tester.pump();
      expect(field('settings.url'), findsOneWidget);
      expect(
        tester.widget<EditableText>(textIn('settings.url')).controller.text,
        'http://a',
      );
      // A key the part does not declare stays in its value.
      expect(m.value(), _stored);
      expect(m.check(), isEmpty);
    },
  );

  test('values belong to the id whatever its part is waiting on', () {
    final catalog = Catalog()..known['b'] = schemaA();
    final m = FormModel(
      schema: record(),
      value: _stored,
      partFor: catalog.call,
    );
    addTearDown(m.dispose);
    m.setValue('provider', 'b');
    expect(m.value(), {'provider': 'b'});
    m.setText('settings.url', 'http://b');
    m.setValue('provider', 'a');
    expect(m.value(), _stored);
    catalog.known['a'] = 'Gone.';
    m.partsChanged();
    expect(m.value(), _stored);
    m.setValue('provider', 'b');
    expect(m.value(), {
      'provider': 'b',
      'settings': {'url': 'http://b'},
    });
  });

  test('a part beside its field, waiting, keeps the keys stored beside it', () {
    final m = FormModel(
      schema: record(),
      value: {'provider': 'a', 'url': 'http://a'},
      partFor: (field) => field.path == 'flat'
          ? FormPartPending(
              field.holder!.asMap()['provider']!.toDart() as String,
            )
          : null,
    );
    addTearDown(m.dispose);
    expect(m.value(), {'provider': 'a', 'url': 'http://a'});
    expect(m.check().keys, ['flat']);
  });

  test(
    'an answer that follows what its own part holds switches once a change',
    () {
      // The part's own `version` names the schema: choosing 2 is another id,
      // which shows empty, whose answer is the first id again.
      FormPart? versioned(FormFieldSlot field) {
        if (field.path != 'settings') return null;
        final version = field.holder?.asMap()['settings']?.asMap()['version'];
        final id = version?.toDart() == '2' ? 'a@2' : 'a';
        return FormPartReady(
          id,
          schema: obj({
            'version': {'type': 'string'},
            if (id == 'a@2') 'extra': {'type': 'string'},
          }),
        );
      }

      final m = FormModel(
        schema: record(),
        value: {'provider': 'a'},
        partFor: versioned,
      );
      addTearDown(m.dispose);
      m.setText('settings.version', '2');
      // Switched to a@2, shown empty; asked again it answers a, which waits
      // for the next change.
      expect(m.value(), {'provider': 'a'});
      m.setText('name', 'x');
      expect(m.value(), {
        'name': 'x',
        'provider': 'a',
        'settings': {'version': '2'},
      });
    },
  );
}
