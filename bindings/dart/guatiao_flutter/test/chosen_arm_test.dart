// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Two arms of a variant that declare one name otherwise: a path is read by
// the arm the value holds, and switching keeps only what stands in the new one.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _text = {'type': 'string'};
const _whole = {'type': 'integer'};
const _secret = {'type': 'string', 'x-sensitive': true};

Map<String, Object?> _arm(String kind, Map<String, Object?> props) => obj({
  'kind': {'const': kind},
  ...props,
});

/// A variant of arms `a` and `b`.
Map<String, Object?> _either(Map<String, Object?> a, Map<String, Object?> b) =>
    {
      'x-variant-tag': 'kind',
      'oneOf': [_arm('a', a), _arm('b', b)],
    };

/// A record with one field, `auth`, of [_either].
Map<String, Object?> _auth(Map<String, Object?> a, Map<String, Object?> b) =>
    obj({'auth': _either(a, b)});

FormModel _model(
  Map<String, Object?> schema, {
  Object? value,
  Map<String, Object?>? form,
  Iterable<String> held = const [],
  PartFor? partFor,
}) {
  final model = FormModel(
    schema: schema,
    value: value,
    form: form,
    held: held,
    partFor: partFor,
  );
  addTearDown(model.dispose);
  return model;
}

Map<String, Object?> _b([Map<String, Object?> rest = const {}]) => {
  'auth': {'kind': 'b', ...rest},
};

Map<String, Object?> _a([Map<String, Object?> rest = const {}]) => {
  'auth': {'kind': 'a', ...rest},
};

void _pick(FormModel model, String name, [String path = 'auth']) =>
    model.chooseVariant(path, model.field(path)!, name);

Object? _held(FormModel model, String key) =>
    (model.value()['auth']! as Map)[key];

List<String> _paths(FormModel model) => [
  for (final slot in model.fields()) slot.path,
];

Future<void> _choose(WidgetTester tester, String path, String choice) async {
  await tester.tap(field(path));
  await tester.pumpAndSettle();
  await tester.tap(find.text(choice).last);
  await tester.pumpAndSettle();
}

bool _obscured(WidgetTester tester, String path) =>
    tester.widget<EditableText>(textIn(path)).obscureText;

String _typed(WidgetTester tester, String path) =>
    tester.widget<EditableText>(textIn(path)).controller.text;

/// `options`, a group with `depth` in one arm and with `host` in the other.
Map<String, Object?> _groups() => _auth(
  {
    'options': obj({'depth': _whole}),
  },
  {
    'options': obj({'host': _text}),
  },
);

void main() {
  setUpAll(setUpGuatiao);

  group('the chosen arm', () {
    testWidgets('a group of the later arm is drawn', (tester) async {
      final model = await show(tester, _groups(), value: _b());
      expect(field('auth.options.host'), findsOneWidget);
      expect(field('auth.options.depth'), findsNothing);
      expect(model.field('auth.options')!.memberKeys, ['host']);
      expect(model.field('auth.options.host'), isNotNull);
      expect(_paths(model), ['auth', 'auth.options', 'auth.options.host']);
    });

    testWidgets('a group is drawn anew as the arm changes', (tester) async {
      final model = await show(tester, _groups(), value: _a());
      expect(field('auth.options.depth'), findsOneWidget);
      await _choose(tester, 'auth', 'b');
      expect(field('auth.options.host'), findsOneWidget);
      expect(field('auth.options.depth'), findsNothing);
      await _choose(tester, 'auth', 'a');
      expect(field('auth.options.depth'), findsOneWidget);
      expect(model.field('auth.options')!.memberKeys, ['depth']);
    });

    test('a list, a map, a choice, a secret and a number', () {
      final model = _model(
        _auth(
          {
            'items': {'type': 'array', 'items': _whole},
            'env': {'type': 'object', 'additionalProperties': _whole},
            'mode': {
              'type': 'string',
              'enum': ['x'],
            },
            'key': _text,
            'n': {'type': 'integer', 'maximum': 5},
          },
          {
            'items': {'type': 'array', 'items': _text},
            'env': {'type': 'object', 'additionalProperties': _text},
            'mode': _text,
            'key': _secret,
            'n': {'type': 'integer', 'maximum': 100},
          },
        ),
        value: _b({'key': 'k'}),
      );
      expect(model.addTextToList('auth.items', 'word'), isNull);
      expect(model.addToMap('auth.env', 'HOME', 'word'), isNull);
      model.setText('auth.env[HOME]', 'other');
      expect(model.field('auth.mode')!.choices, isNull);
      expect(model.field('auth.key')!.sensitive, isTrue);
      final copy = model.copyOf('auth.key')!;
      addTearDown(copy.close);
      expect(copy.isSensitive, isTrue);
      model.setText('auth.n', '50');
      expect(model.issues, isEmpty);
      expect(model.field('auth.n')!.maximum, 100);
      expect(model.field('auth.kind')!.choices, ['b']);
      expect(model.fieldPath('auth.env[HOME]'), 'auth.env');
      expect(model.check(), isEmpty);
    });

    test('an arm the value does not hold answers as the first that does', () {
      for (final value in [
        null,
        {
          'auth': {'kind': 'z'},
        },
      ]) {
        final model = _model(_groups(), value: value);
        expect(model.field('auth.options')!.memberKeys, ['depth']);
        expect(model.field('auth.options.host'), isNull);
      }
      // A name the chosen arm lacks is answered by the arm that has it.
      final model = _model(
        _auth({'only': _whole}, {'other': _text}),
        value: _b(),
      );
      expect(model.field('auth.only')!.isInteger, isTrue);
    });

    test('a variant directly in an arm', () {
      final inner = _either(
        {
          'v': obj({'depth': _whole}),
        },
        {
          'v': obj({'host': _text}),
        },
      );
      final model = _model(
        _auth(
          {
            'inner': _either({'v': _whole}, {'v': _whole}),
          },
          {'inner': inner},
        ),
        value: _b({
          'inner': {'kind': 'b'},
        }),
      );
      expect(model.field('auth.inner.v')!.memberKeys, ['host']);
      expect(model.field('auth.inner.v.host'), isNotNull);
      expect(_paths(model), [
        'auth',
        'auth.inner',
        'auth.inner.v',
        'auth.inner.v.host',
      ]);
    });

    testWidgets('inside entries of lists and maps, at any depth', (
      tester,
    ) async {
      final step = _either(
        {
          'o': obj({
            'list': {'type': 'array', 'items': _whole},
          }),
        },
        {
          'o': obj({
            'list': {'type': 'array', 'items': _text},
            'deep': obj({'host': _text}),
          }),
        },
      );
      final model = await show(
        tester,
        obj({
          'steps': {'type': 'array', 'items': step},
          'named': {
            'type': 'object',
            'additionalProperties': obj({'step': step}),
          },
        }),
        value: {
          'steps': [
            {'kind': 'a'},
            {'kind': 'b'},
          ],
          'named': {
            'x': {
              'step': {'kind': 'b'},
            },
          },
        },
      );
      for (final at in ['steps[1]', 'named[x].step']) {
        expect(field('$at.o.deep.host'), findsOneWidget, reason: at);
        expect(model.field('$at.o.list')!.items!.isText, isTrue, reason: at);
        expect(model.addTextToList('$at.o.list', 'w'), isNull, reason: at);
      }
      expect(model.field('steps[0].o.list')!.items!.isInteger, isTrue);
      expect(model.placesTo('steps[1].o.deep.host').map((p) => p.path), [
        'steps',
        'steps[1]',
        'steps[1].o',
        'steps[1].o.deep',
      ]);
    });

    test('inside a part that is a list of variants', () {
      final model = _model(
        obj({
          'p': {'type': 'array'},
        }),
        value: {
          'p': [
            {'kind': 'b'},
          ],
        },
        partFor: (slot) => slot.path == 'p'
            ? FormPartReady(
                'one',
                schema: {
                  'type': 'array',
                  'items': _either(
                    {
                      'options': obj({'depth': _whole}),
                    },
                    {
                      'options': obj({'host': _text}),
                    },
                  ),
                },
              )
            : null,
      );
      expect(model.field('p[0].options')!.memberKeys, ['host']);
      expect(model.field('p[0].options.host'), isNotNull);
    });

    test('inside a part drawn as a value', () {
      final model = _model(
        obj({
          'p': {'type': 'object'},
        }),
        value: {
          'p': {
            'auth': {'kind': 'b'},
          },
        },
        partFor: (slot) =>
            slot.path == 'p' ? FormPartReady('one', schema: _groups()) : null,
      );
      expect(model.field('p.auth.options')!.memberKeys, ['host']);
      expect(_paths(model), [
        'p',
        'p.auth',
        'p.auth.options',
        'p.auth.options.host',
      ]);
    });

    test('hints and sections are those of the chosen arm', () {
      final model = _model(
        _auth(
          {
            'options': obj({
              'password': _text,
              'depth': {..._whole, 'x-section': 'one'},
            }),
          },
          {
            'options': obj({
              'password': _secret,
              'host': {..._text, 'x-section': 'two'},
            }),
          },
        ),
        value: _b(),
      );
      expect(model.hints('auth.options', 'password').widget, 'password');
      expect(
        model.layout('auth.options').map((group) => group.id),
        contains('two'),
      );
      _pick(model, 'a');
      expect(model.hints('auth.options', 'password').widget, isNull);
      expect(
        model.layout('auth.options').map((group) => group.id),
        contains('one'),
      );
    });

    test('a held path is spelled by the chosen arm', () {
      final model = _model(
        _auth(
          {
            'env': obj({'KEY': _secret}),
          },
          {
            'env': {'type': 'object', 'additionalProperties': _secret},
          },
        ),
        value: _b(),
        held: ['auth.env.KEY'],
      );
      expect(model.mapKeys('auth.env'), ['KEY']);
      expect(model.holds('auth.env[KEY]'), isTrue);
    });

    test('a path in a reason is named by the chosen arm', () {
      final model = _model(
        _auth(
          {
            'o': {'type': 'object', 'additionalProperties': _text},
          },
          {
            'o': obj({'host': _text}),
          },
        ),
        value: _b({
          'o': {'host': 'h'},
        }),
      );
      expect(model.fieldNamedIn('bad auth.o[host] here'), 'auth.o');
      expect(model.fieldNamedIn('bad auth.o.host here'), 'auth.o.host');
    });

    testWidgets('a problem is named by the chosen arm', (tester) async {
      Map<String, Object?> old(String title) => {
        ..._text,
        'title': title,
        'deprecated': true,
      };
      await show(
        tester,
        _auth({'old': old('First')}, {'old': old('Second')}),
        value: _b(),
        problems: const {'auth.old': 'is gone'},
      );
      expect(find.textContaining('Second'), findsOneWidget);
      expect(find.textContaining('First'), findsNothing);
    });
  });

  group('switching keeps what stands', () {
    test('a value of another kind goes, one that can stays', () {
      final model = _model(
        _auth(
          {
            'n': _whole,
            'name': _text,
            'small': {'type': 'integer', 'maximum': 100},
            'big': {'type': 'integer', 'maximum': 100},
            'mode': _text,
          },
          {
            'n': _text,
            'name': {..._text, 'title': 'Server'},
            'small': {'type': 'integer', 'maximum': 10},
            'big': {'type': 'integer', 'maximum': 1000},
            'mode': {
              'type': 'string',
              'enum': ['x'],
            },
          },
        ),
        value: _a({'n': 5, 'name': 'web', 'small': 50, 'big': 50, 'mode': 'y'}),
      );
      _pick(model, 'b');
      expect(model.value(), {
        'auth': {'kind': 'b', 'name': 'web', 'big': 50},
      });
      expect(model.check(), isEmpty);
      expect(model.isChanged, isTrue);
    });

    test('text that did not read goes with its field', () {
      final model = _model(
        _auth({'n': _whole, 'same': _whole}, {'n': _text, 'same': _whole}),
        value: _a(),
      );
      model.setText('auth.n', 'many');
      model.setText('auth.same', 'few');
      _pick(model, 'b');
      expect(model.issues.keys, ['auth.same']);
      expect(model.text('auth.n'), isNull);
      expect(model.text('auth.same'), 'few');
    });

    test('a secret never goes to a plain field', () {
      final model = _model(
        _auth(
          {
            'key': _secret,
            'both': _secret,
            'plain': _text,
            'group': obj({'password': _secret, 'user': _text}),
            'all': {
              ...obj({'user': _text}),
              'x-sensitive': true,
            },
            'list': {'type': 'array', 'items': _secret},
          },
          {
            'key': _text,
            'both': {..._secret, 'title': 'Token'},
            'plain': _secret,
            'group': obj({'password': _text, 'user': _text}),
            'all': obj({'user': _text}),
            'list': {'type': 'array', 'items': _text},
          },
        ),
        value: _a({
          'key': 's1',
          'both': 's2',
          'plain': 'p',
          'group': {'password': 's3', 'user': 'u'},
          'all': {'user': 's4'},
          'list': ['s5'],
        }),
      );
      _pick(model, 'b');
      expect(model.value(), {
        'auth': {
          'kind': 'b',
          'both': 's2',
          'plain': 'p',
          'group': {'user': 'u'},
        },
      });
    });

    test('a secret of no arm that is chosen never goes plain', () {
      final model = _model(
        _auth({'key': _secret}, {'key': _text}),
        value: {
          'auth': {'key': 's'},
        },
      );
      _pick(model, 'b');
      expect(_held(model, 'key'), isNull);
    });

    test('a cleared secret is not put back into a plain field', () {
      final model = _model(
        _auth({'key': _secret}, {'key': _text}),
        value: _a({'key': 'old'}),
      );
      model.clearSecret('auth.key');
      _pick(model, 'b');
      expect(model.isSecretCleared('auth.key'), isFalse);
      model.keepSecret('auth.key');
      expect(_held(model, 'key'), isNull);
    });

    test('a group, a list and a map keep what stands in them', () {
      final model = _model(
        _auth(
          {
            'options': obj({'host': _text, 'depth': _whole}),
            'empty': obj({'depth': _whole}),
            'ports': {'type': 'array', 'items': _whole},
            'words': {'type': 'array', 'items': _text},
            'env': {'type': 'object', 'additionalProperties': _whole},
            'many': {'type': 'array', 'items': _text},
            'rows': {
              'type': 'array',
              'items': obj({'name': _text, 'n': _whole}),
            },
          },
          {
            'options': obj({'host': _text}),
            'empty': obj({'host': _text}),
            'ports': {
              'type': 'array',
              'items': {'type': 'integer', 'maximum': 10},
            },
            'words': {'type': 'array', 'items': _whole},
            'env': {
              'type': 'object',
              'additionalProperties': {'type': 'integer', 'maximum': 10},
            },
            'many': {'type': 'array', 'items': _text, 'maxItems': 1},
            'rows': {
              'type': 'array',
              'items': obj({'name': _text, 'n': _text}),
            },
          },
        ),
        value: _a({
          'options': {'host': 'h', 'depth': 2},
          'empty': {'depth': 2},
          'ports': [1, 20, 3],
          'words': ['x'],
          'env': {'low': 1, 'high': 20},
          'many': ['one', 'two'],
          'rows': [
            {'name': 'r', 'n': 1},
          ],
        }),
      );
      _pick(model, 'b');
      expect(model.value(), {
        'auth': {
          'kind': 'b',
          'options': {'host': 'h'},
          'ports': [1, 3],
          'env': {'low': 1},
          'rows': [
            {'name': 'r'},
          ],
        },
      });
      expect(model.check(), isEmpty);
    });

    test('choosing none first changes nothing of the rule', () {
      final model = _model(
        _auth({'key': _secret}, {'key': _text}),
        value: _a({'key': 'old'}),
      );
      model.clearSecret('auth.key');
      model.chooseVariant('auth', model.field('auth')!, null);
      _pick(model, 'b');
      expect(model.isSecretCleared('auth.key'), isFalse);
      model.keepSecret('auth.key');
      expect(_held(model, 'key'), isNull);
    });

    test('a null entry stays where the new entries take one', () {
      Map<String, Object?> list(Map<String, Object?> items) => {
        'type': 'array',
        'items': items,
      };
      const nullable = {
        'type': ['integer', 'null'],
      };
      final model = _model(
        _auth(
          {'takes': list(_whole), 'refuses': list(_whole)},
          {
            'takes': list(nullable),
            'refuses': list({..._whole, 'minimum': 0}),
          },
        ),
        value: _a({
          'takes': [1, null],
          'refuses': [null, 2],
        }),
      );
      _pick(model, 'b');
      expect(_held(model, 'takes'), [1, null]);
      expect(_held(model, 'refuses'), [2]);
    });

    test('a variant inside is carried by its own arm', () {
      final model = _model(
        _auth(
          {
            'inner': _either({'v': _text, 'w': _whole}, {'v': _text}),
            'gone': _either({'v': _text}, {'v': _text}),
          },
          {
            'inner': _either({'v': _text, 'w': _text}, {'v': _text}),
            'gone': {
              'x-variant-tag': 'kind',
              'oneOf': [
                _arm('c', {'v': _text}),
              ],
            },
          },
        ),
        value: _a({
          'inner': {'kind': 'a', 'v': 'x', 'w': 1},
          'gone': {'kind': 'a', 'v': 'x'},
        }),
      );
      _pick(model, 'b');
      expect(model.value(), {
        'auth': {
          'kind': 'b',
          'inner': {'kind': 'a', 'v': 'x'},
        },
      });
    });

    testWidgets('a plain field that turns secret is masked', (tester) async {
      final model = await show(
        tester,
        _auth({'key': _text}, {'key': _secret}),
        value: _a({'key': 'abc'}),
      );
      expect(_obscured(tester, 'auth.key'), isFalse);
      await _choose(tester, 'auth', 'b');
      expect(_obscured(tester, 'auth.key'), isTrue);
      expect(_typed(tester, 'auth.key'), isEmpty);
      expect(shownTexts(tester), isNot(contains('abc')));
      expect(_held(model, 'key'), 'abc');
    });

    testWidgets('a secret typed is not left in a plain box', (tester) async {
      final model = await show(
        tester,
        _auth({'key': _secret}, {'key': _text}),
        value: _a(),
      );
      await tester.enterText(field('auth.key'), 'hunter2');
      await tester.pump();
      await _choose(tester, 'auth', 'b');
      expect(_obscured(tester, 'auth.key'), isFalse);
      expect(_typed(tester, 'auth.key'), isEmpty);
      expect(shownTexts(tester), isNot(contains('hunter2')));
      expect(_held(model, 'key'), isNull);
    });
  });
}
