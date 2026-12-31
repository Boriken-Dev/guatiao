// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao/guatiao.dart' as guatiao;
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

void main() {
  setUpAll(setUpGuatiao);

  group('controls', () {
    testWidgets('text is typed into the value', (tester) async {
      final m = await show(
        tester,
        obj({
          'name': {'type': 'string'},
        }),
      );
      await tester.enterText(textIn('name'), 'abc');
      await tester.pump();
      expect(m.read('name'), 'abc');
    });

    testWidgets('number and integer read as their kind', (tester) async {
      final m = await show(
        tester,
        obj({
          'ratio': {'type': 'number'},
          'count': {'type': 'integer'},
        }),
      );
      await tester.enterText(textIn('ratio'), '1.5');
      await tester.enterText(textIn('count'), '7');
      await tester.pump();
      expect(m.read('ratio'), 1.5);
      expect(m.read('count'), 7);
    });

    testWidgets('boolean toggles', (tester) async {
      final m = await show(
        tester,
        obj({
          'on': {'type': 'boolean'},
        }),
        value: {'on': false},
      );
      final control = find.descendant(
        of: field('on'),
        matching: find.byWidgetPredicate((w) => w is Switch || w is Checkbox),
      );
      await tester.tap(control.first);
      await tester.pump();
      expect(m.read('on'), true);
    });

    testWidgets('an enum shows its labels', (tester) async {
      final m = await show(
        tester,
        obj({
          'mode': {
            'enum': ['a', 'b'],
            'x-enum-labels': {'a': 'Alpha', 'b': 'Beta'},
          },
        }),
        value: {'mode': 'a'},
      );
      expect(find.text('Alpha'), findsWidgets);
      m.setValue('mode', 'b');
      await tester.pump();
      expect(find.text('Beta'), findsWidgets);
    });

    testWidgets('a suggestion is listed by its label', (tester) async {
      await show(
        tester,
        obj({
          'host': {
            'type': 'string',
            'examples': ['a'],
            'x-enum-labels': {'a': 'Alpha'},
          },
        }),
      );
      await tester.tap(textIn('host'));
      await tester.pumpAndSettle();
      expect(find.text('Alpha'), findsOneWidget);
    });

    testWidgets('a list of values adds and removes', (tester) async {
      final m = await show(
        tester,
        obj({
          'tags': {
            'type': 'array',
            'items': {'type': 'string'},
          },
        }),
        value: {
          'tags': ['x'],
        },
      );
      expect(find.byKey(const Key('form-entry-tags-0')), findsOneWidget);
      m.addToList('tags', 'y');
      await tester.pump();
      expect(find.byKey(const Key('form-entry-tags-1')), findsOneWidget);
      m.removeFromList('tags', 0);
      await tester.pump();
      expect(m.read('tags'), ['y']);
    });

    testWidgets('a list of groups draws each member', (tester) async {
      await show(
        tester,
        obj({
          'agents': {
            'type': 'array',
            'items': obj({
              'name': {'type': 'string'},
            }),
          },
        }),
        value: {
          'agents': [
            {'name': 'one'},
            {'name': 'two'},
          ],
        },
      );
      expect(field('agents[0].name'), findsOneWidget);
      expect(field('agents[1].name'), findsOneWidget);
    });

    testWidgets('a map of values and a map of groups', (tester) async {
      final m = await show(
        tester,
        obj({
          'env': {
            'type': 'object',
            'additionalProperties': {'type': 'string'},
          },
          'hosts': {
            'type': 'object',
            'additionalProperties': obj({
              'port': {'type': 'integer'},
            }),
          },
        }),
        value: {
          'env': {'PATH': '/bin'},
          'hosts': {
            'a': {'port': 1},
          },
        },
      );
      expect(find.byKey(const ValueKey('form-entry-env-PATH')), findsOneWidget);
      expect(field('hosts[a].port'), findsOneWidget);
      m.addToMap('env', 'HOME', '/h');
      await tester.pump();
      expect(m.read('env'), {'PATH': '/bin', 'HOME': '/h'});
    });

    testWidgets('a nested group is drawn', (tester) async {
      await show(
        tester,
        obj({
          'tls': obj({
            'ca': {'type': 'string'},
          }),
        }),
        value: {
          'tls': {'ca': 'x'},
        },
      );
      expect(field('tls.ca'), findsOneWidget);
    });

    testWidgets('a union offers its arms', (tester) async {
      await show(
        tester,
        obj({
          'auth': {
            'x-variant-tag': 'kind',
            'oneOf': [
              obj({
                'kind': {'const': 'none'},
              }),
              obj({
                'kind': {'const': 'token'},
                'token': {'type': 'string'},
              }),
            ],
          },
        }),
      );
      expect(find.byType(DropdownButtonFormField<int>), findsOneWidget);
    });

    testWidgets('a variant with no type takes an arm with fields', (
      tester,
    ) async {
      final m = await show(
        tester,
        obj({
          'auth': {
            'x-variant-tag': 'kind',
            'oneOf': [
              obj({
                'kind': {'const': 'none'},
              }),
              obj({
                'kind': {'const': 'token'},
                'token': {'type': 'string'},
              }),
            ],
          },
          'note': {'type': 'string'},
        }),
        form: {
          'fields': {
            'note': {
              'visibleWhen': {'field': 'auth.token', 'equals': 't'},
            },
          },
        },
      );

      await tester.tap(field('auth'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('token').last);
      await tester.pumpAndSettle();
      await tester.enterText(textIn('auth.token'), 't');
      await tester.pump();

      expect(field('note'), findsOneWidget);
      expect(m.value(), {
        'auth': {'kind': 'token', 'token': 't'},
      });
      expect(m.check(), isEmpty);
    });
  });

  group('form', () {
    testWidgets("sections come in the form's order", (tester) async {
      await show(
        tester,
        obj({
          'a': {'type': 'string', 'x-section': 'second'},
          'b': {'type': 'string', 'x-section': 'first'},
        }),
        form: {
          'sections': [
            {'id': 'first', 'title': 'First part'},
            {'id': 'second', 'title': 'Second part'},
          ],
        },
      );
      final first = tester.getTopLeft(find.text('First part')).dy;
      final second = tester.getTopLeft(find.text('Second part')).dy;
      expect(first, lessThan(second));
    });

    testWidgets('visibleWhen shows a field when its condition holds', (
      tester,
    ) async {
      final m = await show(
        tester,
        obj({
          'tls': {'type': 'boolean'},
          'ca': {'type': 'string'},
        }),
        form: {
          'fields': {
            'ca': {
              'visibleWhen': {'field': 'tls', 'equals': true},
            },
          },
        },
        value: {'tls': false},
      );
      expect(field('ca'), findsNothing);
      m.setValue('tls', true);
      await tester.pump();
      expect(field('ca'), findsOneWidget);
    });

    testWidgets("a provider's form is the one in its meta", (tester) async {
      final m = FormModel.forProvider(
        schema: obj({
          'user': {'type': 'string', 'x-section': 'account'},
        }),
        meta: {
          'form': {
            'sections': [
              {'id': 'account', 'title': 'Account'},
            ],
          },
        },
      );
      addTearDown(m.dispose);
      expect(m.layout().map((g) => g.title), contains('Account'));
    });

    testWidgets('problems are shown', (tester) async {
      await show(
        tester,
        obj({
          'name': {'type': 'string'},
        }),
        problems: {'name': 'Needed here'},
      );
      expect(find.text('Needed here'), findsOneWidget);
    });

    testWidgets('disabled shows every control disabled', (tester) async {
      await show(
        tester,
        obj({
          'name': {'type': 'string'},
        }),
        enabled: false,
      );
      expect(tester.widget<EditableText>(textIn('name')).readOnly, isTrue);
    });
  });

  group('a given form', () {
    final schema = obj({
      'password': {'type': 'string', 'x-sensitive': true},
      'key': {'type': 'string', 'format': 'file-path'},
    });
    const oneHint = <String, Object?>{
      'fields': {
        'key': {'placeholder': 'id_ed25519'},
      },
    };

    testWidgets('keeps the widgets the schema implies', (tester) async {
      final m = await show(tester, schema, form: oneHint);
      expect(m.hints('', 'password').widget, 'password');
      expect(m.hints('', 'key').widget, 'file');
      expect(m.hints('', 'key').placeholder, 'id_ed25519');
    });

    test('laid over the implied one again is the same form', () {
      final once = FormModel(schema: schema, form: oneHint);
      addTearDown(once.dispose);
      final twice = FormModel(schema: schema, form: once.form);
      addTearDown(twice.dispose);
      expect(twice.form, once.form);
      final provider = FormModel.forProvider(
        schema: schema,
        meta: {'form': oneHint},
      );
      addTearDown(provider.dispose);
      expect(provider.form, once.form);
    });
  });

  group('a framed switch', () {
    Widget row(BuildContext context, FormFieldSlot slot, Widget control) => Row(
      children: [
        GestureDetector(
          key: Key('label-${slot.path}'),
          behavior: HitTestBehavior.opaque,
          onTap: slot.toggle,
          child: ExcludeSemantics(child: Text('label of ${slot.path}')),
        ),
        SizedBox(width: 280, height: 40, child: control),
      ],
    );
    final schema = obj({
      'on': {'type': 'boolean'},
      'usual': {'type': 'boolean', 'default': true},
      'fixed': {'type': 'boolean', 'readOnly': true},
      'locked': {'type': 'boolean'},
      'name': {'type': 'string'},
    });

    testWidgets('answers in all of the place a screen reader is told', (
      tester,
    ) async {
      final handle = tester.ensureSemantics();
      final m = await show(tester, schema, frame: row, value: {'on': false});
      final place = tester.getRect(field('on'));
      expect(place.width, 280);
      final drawn = tester.getRect(
        find.descendant(of: field('on'), matching: find.byType(Switch)),
      );
      expect(drawn.width, lessThan(100));
      final told = tester.getSemantics(field('on'));
      expect(told.rect.width, 280);
      for (final (at, on) in [
        (place.center, true),
        (place.centerRight - const Offset(4, 0), false),
        (drawn.center, true),
      ]) {
        final press = await tester.startGesture(at);
        await tester.pump(const Duration(milliseconds: 400));
        await press.up();
        await tester.pump();
        expect(m.read('on'), on, reason: '$at');
      }
      handle.dispose();
    });

    testWidgets("its label's press turns it over, from what it shows", (
      tester,
    ) async {
      final m = await show(tester, schema, frame: row);
      await tester.tap(find.byKey(const Key('label-usual')));
      await tester.pump();
      expect(m.read('usual'), false);
      await tester.tap(find.byKey(const Key('label-on')));
      await tester.pump();
      expect(m.read('on'), true);
    });

    testWidgets('one that may not change answers nowhere', (tester) async {
      final toggles = <String, bool>{};
      final m = await show(
        tester,
        schema,
        value: {'fixed': false, 'locked': false},
        unavailableChoices: {
          'locked': {true: 'needs a licence'},
        },
        frame: (context, slot, control) {
          toggles[slot.path] = slot.toggle != null;
          return row(context, slot, control);
        },
      );
      expect(toggles, {
        'on': true,
        'usual': true,
        'fixed': false,
        'locked': false,
        'name': false,
      });
      for (final path in ['fixed', 'locked']) {
        await tester.tapAt(tester.getCenter(field(path)));
        await tester.pump();
        expect(m.read(path), false, reason: path);
      }
    });
  });

  group('secrets and read-only', () {
    testWidgets('a sensitive writable field is obscured', (tester) async {
      await show(
        tester,
        obj({
          'token': {'type': 'string', 'x-sensitive': true},
        }),
      );
      expect(tester.widget<EditableText>(textIn('token')).obscureText, isTrue);
    });

    testWidgets('a sensitive writable field reveals only what is typed', (
      tester,
    ) async {
      await show(
        tester,
        obj({
          'token': {'type': 'string', 'x-sensitive': true},
        }),
        value: {'token': 'held-secret'},
      );
      expect(tester.widget<EditableText>(textIn('token')).obscureText, isTrue);
      await tester.enterText(textIn('token'), 'typed');
      await tester.tap(find.byKey(const Key('form-reveal-token')));
      await tester.pump();
      final shown = tester.widget<EditableText>(textIn('token'));
      expect(shown.obscureText, isFalse);
      expect(shown.controller.text, 'typed');
      await tester.tap(find.byKey(const Key('form-reveal-token')));
      await tester.pump();
      expect(tester.widget<EditableText>(textIn('token')).obscureText, isTrue);
    });

    testWidgets('revealing a held secret the box does not hold shows nothing', (
      tester,
    ) async {
      await show(
        tester,
        obj({
          'token': {'type': 'string', 'x-sensitive': true},
        }),
        value: {'token': 'held-secret'},
      );
      await tester.tap(find.byKey(const Key('form-reveal-token')));
      await tester.pump();
      expect(tester.widget<EditableText>(textIn('token')).controller.text, '');
      expect(find.text('held-secret'), findsNothing);
    });

    testWidgets('a sensitive read-only field is masked, then revealed', (
      tester,
    ) async {
      await show(
        tester,
        obj({
          'token': {'type': 'string', 'x-sensitive': true, 'readOnly': true},
        }),
        value: {'token': 'hunter2'},
      );
      expect(tester.widget<EditableText>(textIn('token')).obscureText, isTrue);
      expect(find.byKey(const Key('form-copy-token')), findsOneWidget);
      await tester.tap(find.byKey(const Key('form-reveal-token')));
      await tester.pump();
      expect(tester.widget<EditableText>(textIn('token')).obscureText, isFalse);
    });

    testWidgets('what is in a sensitive group is a secret too', (tester) async {
      final m = await show(
        tester,
        obj({
          'login': {
            ...obj({
              'user': {'type': 'string'},
              'pin': {
                'anyOf': [
                  {'type': 'string'},
                  {'type': 'null'},
                ],
              },
            }),
            'x-sensitive': true,
          },
          'keys': {
            'type': 'array',
            'writeOnly': true,
            'items': obj({
              'name': {'type': 'string'},
            }),
          },
          'open': obj({
            'user': {'type': 'string'},
          }),
        }),
        value: {
          'login': {'user': 'held-user', 'pin': 'held-pin'},
          'keys': [
            {'name': 'held-name'},
          ],
          'open': {'user': 'ana'},
        },
      );
      for (final path in ['login.user', 'login.pin', 'keys[0].name']) {
        expect(
          tester.widget<EditableText>(textIn(path)).obscureText,
          isTrue,
          reason: path,
        );
        expect(m.field(path)!.sensitive, isTrue, reason: path);
      }
      for (final held in ['held-user', 'held-pin', 'held-name']) {
        expect(find.text(held), findsNothing);
      }
      expect(find.text('ana'), findsOneWidget);
      expect(m.field('open.user')!.sensitive, isFalse);
      await tester.enterText(textIn('login.pin'), 'new');
      await tester.pump();
      expect(m.read('login'), {'user': 'held-user', 'pin': 'new'});
    });

    testWidgets('readOnly is not editable', (tester) async {
      await show(
        tester,
        obj({
          'id': {'type': 'string', 'readOnly': true},
        }),
        value: {'id': 'fixed'},
      );
      expect(tester.widget<EditableText>(textIn('id')).readOnly, isTrue);
    });
  });

  group('bytes and base64', () {
    final schema = obj({
      'blob': {'type': 'bytes', 'contentMediaType': 'image/png'},
    });

    testWidgets('pick fills the field and shows its size', (tester) async {
      final m = await show(
        tester,
        schema,
        onPickBytes: (path, field) async => Uint8List.fromList([1, 2, 3]),
        onSaveBytes: (path, bytes, field) async {},
      );
      await tester.tap(find.byKey(const Key('form-pick-blob')));
      await tester.pumpAndSettle();
      expect(m.holds('blob'), isTrue);
      expect(find.byKey(const Key('form-size-blob')), findsOneWidget);
      expect(find.byKey(const Key('form-save-blob')), findsOneWidget);
      expect(find.textContaining('image/png'), findsWidgets);
    });

    testWidgets('save hands the bytes out', (tester) async {
      Uint8List? saved;
      await show(
        tester,
        schema,
        onPickBytes: (path, field) async => Uint8List.fromList([9, 8]),
        onSaveBytes: (path, bytes, field) async => saved = bytes,
      );
      await tester.tap(find.byKey(const Key('form-pick-blob')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('form-save-blob')));
      await tester.pumpAndSettle();
      expect(saved, [9, 8]);
    });

    testWidgets('a base64 string is checked', (tester) async {
      final m = await show(
        tester,
        obj({
          'data': {'type': 'string', 'contentEncoding': 'base64'},
        }),
      );
      await tester.enterText(textIn('data'), '!!not base64!!');
      await tester.pump();
      expect(m.issues, contains('data'));
      await tester.enterText(textIn('data'), 'aGVsbG8=');
      await tester.pump();
      expect(m.issues, isNot(contains('data')));
    });
  });

  group('unavailable', () {
    testWidgets('a field is disabled with its reason, value kept', (
      tester,
    ) async {
      final m = await show(
        tester,
        obj({
          'a': {'type': 'string'},
          'b': {'type': 'string'},
        }),
        value: {'a': 'kept', 'b': 'free'},
        unavailable: {'a': 'You lack the role'},
      );
      expect(find.text('You lack the role'), findsOneWidget);
      expect(find.byKey(const Key('form-unavailable-a')), findsOneWidget);
      expect(find.byKey(const Key('form-unavailable-b')), findsNothing);
      expect(tester.widget<EditableText>(textIn('a')).readOnly, isTrue);
      expect(tester.widget<EditableText>(textIn('b')).readOnly, isFalse);
      expect(m.read('a'), 'kept');
    });

    testWidgets('a radio choice is disabled with its reason, value kept', (
      tester,
    ) async {
      final m = await show(
        tester,
        obj({
          'mode': {
            'enum': ['a', 'b'],
          },
        }),
        form: {
          'fields': {
            'mode': {'widget': 'radio'},
          },
        },
        value: {'mode': 'a'},
        unavailableChoices: {
          'mode': {'b': 'Needs approval'},
        },
      );
      expect(find.text('Needs approval'), findsOneWidget);
      final b = tester.widget<RadioListTile<int>>(
        find.byKey(const Key('form-choice-mode-1')),
      );
      final a = tester.widget<RadioListTile<int>>(
        find.byKey(const Key('form-choice-mode-0')),
      );
      expect(b.enabled, isFalse);
      expect(a.enabled, isTrue);
      expect(m.read('mode'), 'a');
    });

    testWidgets('a dropdown choice shows its reason, value kept', (
      tester,
    ) async {
      final m = await show(
        tester,
        obj({
          'mode': {
            'enum': ['a', 'b'],
          },
        }),
        value: {'mode': 'a'},
        unavailableChoices: {
          'mode': {'b': 'Needs approval'},
        },
      );
      await tester.tap(find.byType(DropdownButtonFormField<int>).first);
      await tester.pumpAndSettle();
      expect(find.text('Needs approval'), findsOneWidget);
      expect(m.read('mode'), 'a');
    });
  });

  group('whether it may be saved', () {
    FormModel model(
      Map<String, Object?> schema, {
      Map<String, Object?>? form,
      Object? value,
    }) {
      final m = FormModel(schema: schema, form: form, value: value);
      addTearDown(m.dispose);
      return m;
    }

    test('text that did not read is named', () {
      final m = model(
        obj({
          'count': {'type': 'integer'},
        }),
      );
      m.setText('count', '12a');
      expect(m.check(), {'count': m.issues['count']});
    });

    test('a required field with nothing and no default is named', () {
      final m = model({
        ...obj({
          'name': {'type': 'string'},
          'port': {'type': 'integer', 'default': 80},
          'note': {'type': 'string'},
        }),
        'required': ['name', 'port'],
      });
      expect(m.check().keys, ['name']);
      m.setText('name', 'a');
      expect(m.check(), isEmpty);
    });

    test("a field's own schema is checked", () {
      final m = model(
        obj({
          'ratio': {'type': 'number', 'exclusiveMinimum': 0},
          'step': {'type': 'integer', 'multipleOf': 5},
          'code': {'type': 'string', 'minLength': 3, 'maxLength': 4},
          'tags': {
            'type': 'array',
            'items': {'type': 'string'},
            'maxItems': 1,
          },
        }),
        value: {
          'ratio': 0,
          'step': 7,
          'code': 'ab',
          'tags': ['a', 'b'],
        },
      );
      expect(m.check().keys.toSet(), {'ratio', 'step', 'code', 'tags'});
      m
        ..setText('ratio', '0.5')
        ..setText('step', '10')
        ..setText('code', 'abc')
        ..removeFromList('tags', 1);
      expect(m.check(), isEmpty);
    });

    test('typing breaks a plain field\'s bounds in its issues', () {
      final m = model(
        obj({
          'ratio': {'type': 'number', 'exclusiveMaximum': 1},
          'step': {'type': 'integer', 'multipleOf': 5},
          'code': {'type': 'string', 'maxLength': 2},
        }),
      );
      m
        ..setText('ratio', '1')
        ..setText('step', '7')
        ..setText('code', 'abc');
      expect(m.issues.keys.toSet(), {'ratio', 'step', 'code'});
      // Held and flagged, as a value below its minimum is.
      expect(m.read('step'), 7);
      m
        ..setText('ratio', '0.5')
        ..setText('step', '10')
        ..setText('code', 'ab');
      expect(m.issues, isEmpty);
    });

    test('a secret holding the placeholder is held, not checked', () {
      final m = model(
        {
          ...obj({
            'token': {'type': 'string', 'x-sensitive': true, 'minLength': 20},
          }),
          'required': ['token'],
        },
        value: {'token': '[redacted]'},
      );
      expect(m.check(placeholder: '[redacted]'), isEmpty);
      expect(m.check().keys, ['token']);
    });

    test(
      'a hidden field, and the members of a hidden one, are not checked',
      () {
        final m = model(
          {
            ...obj({
              'tls': {'type': 'boolean'},
              'ca': {'type': 'string'},
              'proxy': {
                ...obj({
                  'host': {'type': 'string'},
                }),
                'required': ['host'],
              },
            }),
            'required': ['ca'],
          },
          form: {
            'fields': {
              'ca': {
                'visibleWhen': {'field': 'tls', 'equals': true},
              },
              'proxy': {
                'visibleWhen': {'field': 'tls', 'equals': true},
              },
            },
          },
          value: {'tls': false, 'proxy': <String, Object?>{}},
        );
        expect(m.check(), isEmpty);
        m.setValue('tls', true);
        expect(m.check().keys.toSet(), {'ca', 'proxy.host'});
      },
    );

    test('a field the app fills is not checked, nor what is under it', () {
      final m = model(
        {
          ...obj({
            'id': {'type': 'string'},
            'owner': {
              ...obj({
                'name': {'type': 'string'},
              }),
              'required': ['name'],
            },
          }),
          'required': ['id', 'owner'],
        },
        value: {'owner': <String, Object?>{}},
      );
      expect(m.check().keys.toSet(), {'id', 'owner.name'});
      expect(m.check(except: {'id', 'owner'}), isEmpty);
    });

    test('a pattern is checked only where the library enforces one', () {
      final m = model(
        obj({
          'code': {'type': 'string', 'pattern': r'^[a-z]+$'},
        }),
        value: {'code': 'ABC'},
      );
      final schema = guatiao.Value.fromDart({
        'type': 'string',
        'pattern': r'^a$',
      });
      final probe = guatiao.Value.fromDart('b');
      final bool enforced;
      try {
        enforced = guatiao.validate(schema, probe) != null;
      } finally {
        schema.close();
        probe.close();
      }
      // A library built without core's `regex` carries a pattern unchecked,
      // and the form says nothing a second way.
      expect(m.check().keys, enforced ? ['code'] : isEmpty);
    });

    test('its paths are those of problems and fieldNamedIn', () {
      final m = model(
        obj({
          'tls': {
            ...obj({
              'ca': {'type': 'string', 'minLength': 2},
            }),
          },
          'agents': {
            'type': 'array',
            'items': {
              ...obj({
                'name': {'type': 'string'},
              }),
              'required': ['name'],
            },
          },
        }),
        value: {
          'tls': {'ca': 'x'},
          'agents': [
            {'name': 'one'},
            <String, Object?>{},
          ],
        },
      );
      final found = m.check();
      expect(found.keys.toSet(), {'tls.ca', 'agents[1].name'});
      expect(m.fieldNamedIn("field 'tls.ca' expects more"), 'tls.ca');
    });

    testWidgets('its answer shows on each field as problems', (tester) async {
      final schema = {
        ...obj({
          'tls': obj({
            'ca': {'type': 'string', 'minLength': 2},
          }),
          'agents': {
            'type': 'array',
            'items': {
              ...obj({
                'name': {'type': 'string'},
              }),
              'required': ['name'],
            },
          },
        }),
      };
      final value = {
        'tls': {'ca': 'x'},
        'agents': [<String, Object?>{}],
      };
      final probe = FormModel(schema: schema, value: value);
      final found = probe.check();
      probe.dispose();
      await show(tester, schema, value: value, problems: found);
      for (final MapEntry(:key, :value) in found.entries) {
        expect(
          find.descendant(of: field(key), matching: find.text(value)),
          findsOneWidget,
          reason: key,
        );
      }
    });

    test('keys the form does not draw stay, and are not checked', () {
      final m = model(
        {
          ...obj({
            'name': {'type': 'string'},
          }),
          'additionalProperties': false,
        },
        value: {'name': 'a', 'extra': 5},
      );
      expect(m.value(), {'name': 'a', 'extra': 5});
      expect(m.shownValue(), {'name': 'a', 'extra': 5});
      expect(m.check(), isEmpty);
    });
  });

  test('a form written more than one level down is read there', () {
    final listen = {
      'type': 'object',
      'properties': {
        'tls': {'type': 'boolean'},
        'address': {'type': 'string'},
        'certificate': {'type': 'string'},
      },
    };
    final around = {
      'form': {
        'fields': {
          'listen': {
            'form': {
              'fields': {
                'address': {'placeholder': '[::]:443'},
                'certificate': {
                  'visibleWhen': {'field': 'tls', 'equals': true},
                },
              },
            },
          },
        },
      },
    };
    final m = FormModel(
      schema: obj({
        'fronts': {
          'type': 'array',
          'items': obj({'listen': listen}),
        },
        'group': obj({'listen': listen}),
      }),
      form: {
        'fields': {'fronts': around, 'group': around},
      },
      value: {
        'fronts': [
          {
            'listen': {'tls': false},
          },
          {
            'listen': {'tls': true},
          },
        ],
      },
    );
    addTearDown(m.dispose);
    for (final path in [
      'fronts[0].listen',
      'fronts[1].listen',
      'group.listen',
    ]) {
      expect(m.hints(path, 'address').placeholder, '[::]:443', reason: path);
    }
    expect(m.isVisible('fronts[0].listen', 'certificate'), isFalse);
    expect(m.isVisible('fronts[1].listen', 'certificate'), isTrue);
    expect(m.isVisible('group.listen', 'certificate'), isFalse);
  });

  group('the value as shown', () {
    final hiding = {
      'fields': {
        'ca': {
          'visibleWhen': {'field': 'tls', 'equals': true},
        },
        'tls_opts': {
          'visibleWhen': {'field': 'tls', 'equals': true},
        },
        'agents': {
          'form': {
            'fields': {
              'token': {
                'visibleWhen': {'field': 'auth', 'equals': true},
              },
            },
          },
        },
      },
    };
    final schema = obj({
      'tls': {'type': 'boolean'},
      'ca': {'type': 'string'},
      'tls_opts': obj({
        'verify': {'type': 'boolean'},
      }),
      'agents': {
        'type': 'array',
        'items': obj({
          'name': {'type': 'string'},
          'auth': {'type': 'boolean'},
          'token': {'type': 'string'},
        }),
      },
    });

    test('a hidden field is left out at any depth', () {
      final m = FormModel(
        schema: schema,
        form: hiding,
        value: {
          'tls': false,
          'ca': 'pem',
          'tls_opts': {'verify': true},
          'agents': [
            {'name': 'a', 'auth': false, 'token': 't'},
            {'name': 'b', 'auth': true, 'token': 'u'},
          ],
        },
      );
      addTearDown(m.dispose);
      expect(m.shownValue(), {
        'tls': false,
        'agents': [
          {'name': 'a', 'auth': false},
          {'name': 'b', 'auth': true, 'token': 'u'},
        ],
      });
      // The whole value is still the whole value.
      expect(m.value()['ca'], 'pem');
    });

    test('issues come only from the fields shown', () {
      final m = FormModel(
        schema: obj({
          'tls': {'type': 'boolean'},
          'port': {'type': 'integer'},
          'ca': {'type': 'integer'},
        }),
        form: {
          'fields': {
            'ca': {
              'visibleWhen': {'field': 'tls', 'equals': true},
            },
          },
        },
        value: {'tls': false},
      );
      addTearDown(m.dispose);
      m
        ..setText('port', 'x')
        ..setText('ca', 'y');
      final issues = <String, String>{};
      m.shownValue(issues: issues);
      expect(issues.keys, ['port']);
    });

    test('a hidden secret held since the start stays until touched', () {
      final secretSchema = obj({
        'tls': {'type': 'boolean'},
        'ca': {'type': 'string', 'x-sensitive': true},
        'tls_opts': obj({
          'key': {'type': 'string', 'x-sensitive': true},
          'verify': {'type': 'boolean'},
        }),
      });
      final m = FormModel(
        schema: secretSchema,
        form: {
          'fields': {
            'ca': (hiding['fields'] as Map)['ca'],
            'tls_opts': (hiding['fields'] as Map)['tls_opts'],
          },
        },
        value: {
          'tls': true,
          'ca': '[redacted]',
          'tls_opts': {'key': '[redacted]', 'verify': true},
        },
      );
      addTearDown(m.dispose);
      m.setValue('tls', false);
      // Leaving them out would remove them.
      expect(m.shownValue(), {
        'tls': false,
        'ca': '[redacted]',
        'tls_opts': {'key': '[redacted]'},
      });
      m.setValue('tls', true);
      m.setText('ca', 'new');
      m.setValue('tls', false);
      expect(m.shownValue(), {
        'tls': false,
        'tls_opts': {'key': '[redacted]'},
      });
    });
  });

  group('clearing a secret', () {
    final schema = obj({
      'user': {'type': 'string'},
      'token': {'type': 'string', 'x-sensitive': true},
      'key': {'type': 'string', 'x-sensitive': true},
    });

    test('clearSecret removes what is held, keepSecret takes it back', () {
      final m = FormModel(schema: schema, value: {'token': 'held', 'key': 'k'});
      addTearDown(m.dispose);
      m.clearSecret('token');
      expect(m.holds('token'), isFalse);
      expect(m.isSecretCleared('token'), isTrue);
      expect(m.isSecretCleared('key'), isFalse);
      expect(m.keepSecret('token'), isTrue);
      expect(m.read('token'), 'held');
      expect(m.isSecretCleared('token'), isFalse);
      // Typed over, then kept: what was held comes back.
      m.setText('token', 'typed');
      expect(m.keepSecret('token'), isTrue);
      expect(m.read('token'), 'held');
    });

    test('keepSecret where nothing was held answers false', () {
      final m = FormModel(schema: schema);
      addTearDown(m.dispose);
      m.setText('token', 'typed');
      expect(m.keepSecret('token'), isFalse);
    });

    test('redact, fill in, clear one: unredact gives the rest back', () {
      final stored = {'user': 'a', 'token': 's1', 'key': 's2'};
      final shown = guatiao.redact(schema, stored);
      final m = FormModel(schema: schema, value: shown);
      shown.close();
      addTearDown(m.dispose);
      m
        ..setText('user', 'b')
        ..clearSecret('token');
      final back = guatiao.unredact(schema, m.value(), stored);
      addTearDown(back.close);
      expect(back.toDart(), {'user': 'b', 'key': 's2'});
    });

    testWidgets('emptying the box keeps what is held', (tester) async {
      final m = await show(tester, schema, value: {'token': 'held'});
      await tester.enterText(textIn('token'), 'typed');
      await tester.pump();
      expect(m.read('token'), 'typed');
      await tester.enterText(textIn('token'), '');
      await tester.pump();
      expect(m.read('token'), 'held');
    });

    testWidgets('the clear button forgets it, and keep brings it back', (
      tester,
    ) async {
      final m = await show(tester, schema, value: {'token': 'held'});
      await tester.tap(find.byKey(const Key('form-clear-token')));
      await tester.pump();
      expect(m.holds('token'), isFalse);
      // Typing then emptying after a clear leaves nothing held.
      await tester.enterText(textIn('token'), 'typed');
      await tester.pump();
      await tester.enterText(textIn('token'), '');
      await tester.pump();
      expect(m.holds('token'), isFalse);
      await tester.tap(find.byKey(const Key('form-keep-token')));
      await tester.pump();
      expect(m.read('token'), 'held');
      expect(find.byKey(const Key('form-clear-token')), findsOneWidget);
      expect(find.text('held'), findsNothing);
    });

    test('a cleared secret in a list entry moves with its entry', () {
      final m = FormModel(
        schema: obj({
          'agents': {
            'type': 'array',
            'items': obj({
              'name': {'type': 'string'},
              'token': {'type': 'string', 'x-sensitive': true},
            }),
          },
        }),
        value: {
          'agents': [
            {'name': 'a', 'token': 'ta'},
            {'name': 'b', 'token': 'tb'},
            {'name': 'c', 'token': 'tc'},
          ],
        },
      );
      addTearDown(m.dispose);
      m.clearSecret('agents[0].token');
      m.moveInList('agents', 0, 2);
      expect(m.read('agents'), [
        {'name': 'b', 'token': 'tb'},
        {'name': 'c', 'token': 'tc'},
        {'name': 'a'},
      ]);
      expect(m.isSecretCleared('agents[2].token'), isTrue);
      expect(m.isSecretCleared('agents[0].token'), isFalse);
      expect(m.keepSecret('agents[2].token'), isTrue);
      expect(m.read('agents[2]'), {'name': 'a', 'token': 'ta'});
      expect(m.read('agents[0].token'), 'tb');
    });
  });
}
