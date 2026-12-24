// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Parts and held paths inside the entries of a map of groups, whose keys
// need not be bare names, and however the app spells the path.
import 'package:flutter/widgets.dart' show EditableText;
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

const _secret = 'secret-of-a';

Map<String, Object?> record() => obj({
  'sources': {
    'type': 'object',
    'additionalProperties': obj({
      'provider': {'type': 'string'},
      'settings': {'type': 'object', 'format': 'flat'},
      'note': {'type': 'string', 'x-sensitive': true},
    }),
  },
});

FormPart? besideParts(FormFieldSlot field) {
  if (field.schema.format != 'flat') return null;
  final chosen = field.holder?.asMap()['provider']?.toDart();
  if (chosen is! String) return null;
  return FormPartReady(
    chosen,
    beside: true,
    schema: obj({
      'repo': {'type': 'string', 'title': 'Repository of $chosen'},
      'token': {'type': 'string', 'x-sensitive': true},
    }),
  );
}

void main() {
  setUpAll(setUpGuatiao);

  for (final key in ['github', 'a.b', 'a b', 'say "hi"', '5', 'x]y']) {
    testWidgets('a part beside its field in the entry $key is drawn once', (
      tester,
    ) async {
      final entry = keyedPath('sources', key);
      final m = await show(
        tester,
        record(),
        value: {
          'sources': {
            key: {'provider': 'a', 'repo': 'x/y', 'token': _secret},
          },
        },
        partFor: besideParts,
      );
      expect(m.layout(entry).expand((group) => group.fields), [
        'provider',
        'settings',
        'repo',
        'token',
        'note',
      ]);
      expect(m.field('$entry.repo')?.title, 'Repository of a');
      expect(field('$entry.repo'), findsOneWidget);
      await tester.enterText(textIn('$entry.repo'), 'z');
      expect(m.value(), {
        'sources': {
          key: {'provider': 'a', 'repo': 'z', 'token': _secret},
        },
      });
      expect(m.fieldNamedIn('$entry.repo is wrong'), '$entry.repo');

      await tester.enterText(textIn('$entry.provider'), 'b');
      await tester.pump();
      expect('${m.value()}', isNot(contains(_secret)));
      expect(
        tester.widget<EditableText>(textIn('$entry.repo')).controller.text,
        '',
      );
      await tester.enterText(textIn('$entry.provider'), 'a');
      expect(m.value(), {
        'sources': {
          key: {'provider': 'a', 'repo': 'z', 'token': _secret},
        },
      });
    });
  }

  test('each entry of the map keeps its own', () {
    final m = FormModel(
      schema: record(),
      value: {
        'sources': {
          'one': {'provider': 'a', 'token': _secret},
          'two': {'provider': 'b'},
        },
      },
      partFor: besideParts,
    );
    addTearDown(m.dispose);
    m.setText('sources[one].provider', 'b');
    m.setText('sources[two].provider', 'a');
    expect('${m.value()}', isNot(contains(_secret)));
    m.setText('sources[one].provider', 'a');
    expect(m.read('sources[one].token'), _secret);
    expect(m.holds('sources[two].token'), isFalse);
  });

  for (final spelled in ['sources.github.note', 'sources[github].note']) {
    testWidgets('a held path named $spelled is held where the form draws it', (
      tester,
    ) async {
      final m = await show(
        tester,
        record(),
        value: {
          'sources': {
            'github': {'provider': 'a'},
          },
        },
        held: [spelled],
      );
      expect(m.holds('sources[github].note'), isTrue);
      expect(find.text(const FormWords().secretHeld), findsOneWidget);
      expect(m.value(placeholder: '***'), {
        'sources': {
          'github': {'provider': 'a', 'note': '***'},
        },
      });
      await tester.enterText(textIn('sources[github].note'), 'typed');
      expect(m.value(placeholder: '***'), {
        'sources': {
          'github': {'provider': 'a', 'note': 'typed'},
        },
      });
    });
  }

  test("a part's held path is held in the entry's own spelling", () {
    final m = FormModel(
      schema: record(),
      value: {
        'sources': {
          'github': {'provider': 'a'},
        },
      },
      partFor: (field) {
        final part = besideParts(field);
        return part is FormPartReady
            ? FormPartReady(
                part.id,
                schema: part.schema,
                beside: true,
                held: const ['token'],
              )
            : part;
      },
    );
    addTearDown(m.dispose);
    expect(m.holds('sources[github].token'), isTrue);
    m.setText('sources[github].token', 'typed');
    expect(m.value(placeholder: '***'), {
      'sources': {
        'github': {'provider': 'a', 'token': 'typed'},
      },
    });
  });
}
