// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The entries of a list or a map of variants: each drawn as an entry, with
// its choice and the fields of the arm it holds, and walked as such.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _text = {'type': 'string'};
final _nothing = FieldSchema(const {});

Map<String, Object?> _arm(
  String kind,
  Map<String, Object?> props, {
  List<String> required = const [],
}) => {
  ...obj({
    'kind': {'const': kind},
    ...props,
  }),
  if (required.isNotEmpty) 'required': required,
};

/// A step: a command run, or a wait.
Map<String, Object?> _step() => {
  'x-variant-tag': 'kind',
  'oneOf': [
    _arm('run', {'command': _text, 'note': _text}, required: ['command']),
    _arm('wait', {
      'seconds': {'type': 'integer'},
      'note': _text,
    }),
  ],
};

Map<String, Object?> _steps([Map<String, Object?>? items]) => obj({
  'steps': {'type': 'array', 'items': items ?? _step()},
});

const _run = {'kind': 'run', 'command': 'ls'};
const _wait = {'kind': 'wait', 'seconds': 5};

List<String> _paths(FormModel model) => [
  for (final slot in model.fields()) slot.path,
];

/// Picks [choice] in the choice of the entry at [path].
Future<void> _pick(WidgetTester tester, String path, String choice) async {
  await tester.tap(field(path));
  await tester.pumpAndSettle();
  await tester.tap(find.text(choice).last);
  await tester.pumpAndSettle();
}

Future<void> _press(WidgetTester tester, String key) async {
  await tester.tap(find.byKey(Key(key)));
  await tester.pumpAndSettle();
}

/// The arm the choice of the entry at [path] shows, or `null` for none.
int? _chosen(WidgetTester tester, String path) =>
    tester.state<FormFieldState<int>>(field(path)).value;

class _Titles extends FormWords {
  const _Titles();

  @override
  String? entryOf(String path, String fieldPath, FieldSchema field) =>
      'Step at $path';
}

void main() {
  setUpAll(setUpGuatiao);

  group('reading', () {
    testWidgets('each entry has its choice and its arm fields', (tester) async {
      final m = await show(
        tester,
        _steps(),
        value: {
          'steps': [_run, _wait],
        },
      );
      expect(find.byType(InputChip), findsNothing);
      expect(find.text('Steps 1'), findsOneWidget);
      expect(find.text('Steps 2'), findsOneWidget);
      expect(_chosen(tester, 'steps[0]'), 0);
      expect(_chosen(tester, 'steps[1]'), 1);
      expect(
        tester.widget<EditableText>(textIn('steps[0].command')).controller.text,
        'ls',
      );
      expect(field('steps[1].seconds'), findsOneWidget);
      expect(field('steps[1].command'), findsNothing);
      expect(find.byKey(const Key('form-remove-steps-0')), findsOneWidget);
      expect(_paths(m), [
        'steps',
        'steps[0]',
        'steps[0].command',
        'steps[0].note',
        'steps[1]',
        'steps[1].seconds',
        'steps[1].note',
      ]);
      expect(m.placesTo('steps[1].seconds'), [
        (path: 'steps', isEntry: false),
        (path: 'steps[1]', isEntry: true),
      ]);
      expect(m.fields()[1].title, 'Kind');
      expect(m.check(), isEmpty);
      expect(m.openValue(), {
        'steps': [_run, _wait],
      });
    });

    testWidgets('moving an entry takes what it holds along', (tester) async {
      final m = await show(
        tester,
        _steps(),
        value: {
          'steps': [_run, _wait],
        },
      );
      m.refuse('steps[1].seconds', 'soon', 'not a number');
      await tester.pumpAndSettle();
      await _press(tester, 'form-up-steps-1');
      expect(m.check().keys, ['steps[0].seconds']);
      expect(field('steps[0].seconds'), findsOneWidget);
      expect(field('steps[1].command'), findsOneWidget);
      await _press(tester, 'form-remove-steps-0');
      expect(m.check(), isEmpty);
      expect(m.value(), {
        'steps': [_run],
      });
    });
  });

  group('adding', () {
    testWidgets('a new entry holds no arm, and one is needed', (tester) async {
      final added = <String>[];
      final m = await show(
        tester,
        _steps(),
        value: {'steps': <Object?>[]},
        onAdded: (path, {required pressed}) => added.add(path),
      );
      await _press(tester, 'form-add-steps');
      expect(added, ['steps[0]']);
      expect(m.value(), {
        'steps': [<String, Object?>{}],
      });
      expect(m.openValue(), {
        'steps': [<String, Object?>{}],
      });
      expect(_chosen(tester, 'steps[0]'), isNull);
      expect(field('steps[0].command'), findsNothing);
      expect(m.check(), {'steps[0]': const FormWords().needed(_nothing)});
      await _pick(tester, 'steps[0]', 'run');
      expect(m.value(), {
        'steps': [
          {'kind': 'run'},
        ],
      });
      expect(m.check().keys, ['steps[0].command']);
      await tester.enterText(textIn('steps[0].command'), 'ls');
      expect(m.check(), isEmpty);
    });

    testWidgets('a default says what a new entry is', (tester) async {
      final m = await show(
        tester,
        _steps({..._step(), 'default': _wait}),
        value: {'steps': <Object?>[]},
      );
      await _press(tester, 'form-add-steps');
      expect(m.value(), {
        'steps': [_wait],
      });
      expect(_chosen(tester, 'steps[0]'), 1);
    });

    testWidgets('a single arm is what a new entry is', (tester) async {
      final m = await show(
        tester,
        _steps({
          'x-variant-tag': 'kind',
          'oneOf': [
            _arm('run', {'command': _text}),
          ],
        }),
        value: {'steps': <Object?>[]},
      );
      await _press(tester, 'form-add-steps');
      expect(m.value(), {
        'steps': [
          {'kind': 'run'},
        ],
      });
      expect(field('steps[0].command'), findsOneWidget);
    });

    testWidgets('newEntry, entryOf and entryBuilder serve it', (tester) async {
      final asked = <String>[];
      final slots = <String, FormEntrySlot>{};
      final model = FormModel(
        schema: _steps(),
        value: {'steps': <Object?>[]},
        words: const _Titles(),
      );
      addTearDown(model.dispose);
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SingleChildScrollView(
              child: IntakeFormView(
                model: model,
                newEntry: (slot) {
                  asked.add(slot.path);
                  return _run;
                },
                entryBuilder: (context, slot, standard) {
                  slots[slot.path] = slot;
                  return Column(
                    children: [
                      Text(slot.title),
                      ...slot.buttons,
                      ...slot.members.values,
                    ],
                  );
                },
              ),
            ),
          ),
        ),
      );
      await _press(tester, 'form-add-steps');
      expect(asked, ['steps']);
      expect(model.value(), {
        'steps': [_run],
      });
      expect(find.text('Step at steps[0]'), findsOneWidget);
      expect(slots['steps[0]']!.members.keys, ['kind', 'command', 'note']);
      expect(slots['steps[0]']!.advanced, isEmpty);
      expect(field('steps[0]'), findsOneWidget);
      expect(field('steps[0].command'), findsOneWidget);
      await _pick(tester, 'steps[0]', 'wait');
      expect(slots['steps[0]']!.members.keys, ['kind', 'seconds', 'note']);
    });
  });

  group('checking', () {
    testWidgets('an entry and its fields answer each for itself', (
      tester,
    ) async {
      final m = await show(
        tester,
        _steps(),
        value: {
          'steps': [
            {'kind': 'run'},
            {'kind': 'walk'},
            'text',
            {'note': 'n'},
            {'kind': 'wait', 'seconds': 'x'},
          ],
        },
      );
      expect(m.check().keys, [
        'steps[0].command',
        'steps[1]',
        'steps[2]',
        'steps[3]',
        'steps[4].seconds',
      ]);
      expect(m.check()['steps[3]'], const FormWords().needed(_nothing));
    });

    testWidgets('the list still answers for its count', (tester) async {
      final m = await show(
        tester,
        obj({
          'steps': {'type': 'array', 'items': _step(), 'minItems': 3},
        }),
        value: {
          'steps': [_run],
        },
      );
      expect(m.check().keys, ['steps']);
    });
  });

  testWidgets('choosing another arm keeps what both declare', (tester) async {
    final m = await show(
      tester,
      _steps(),
      value: {
        'steps': [
          {'kind': 'run', 'command': 'ls', 'note': 'n'},
        ],
      },
    );
    m.refuse('steps[0].command', 'x', 'no');
    await tester.pumpAndSettle();
    await _pick(tester, 'steps[0]', 'wait');
    expect(m.value(), {
      'steps': [
        {'kind': 'wait', 'note': 'n'},
      ],
    });
    // What was refused of a field the new arm has not is forgotten.
    expect(m.check(), isEmpty);
    expect(field('steps[0].command'), findsNothing);
    expect(field('steps[0].seconds'), findsOneWidget);
    // With no arm chosen, the entry stays.
    m.chooseVariant('steps[0]', m.field('steps[0]')!, null);
    await tester.pumpAndSettle();
    expect(m.value(), {
      'steps': [<String, Object?>{}],
    });
    expect(field('steps[0]'), findsOneWidget);
  });

  testWidgets('a problem inside an entry is said on its field', (tester) async {
    final focus = FormFocusController();
    final model = FormModel(
      schema: _steps(),
      value: {
        'steps': [_run, _run],
      },
    );
    addTearDown(model.dispose);
    const problems = {'steps[1].command': 'no such command'};
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(
            child: IntakeFormView(
              model: model,
              problems: problems,
              focusController: focus,
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(
      find.descendant(
        of: field('steps[1].command'),
        matching: find.text('no such command'),
      ),
      findsOneWidget,
    );
    expect(find.text('no such command'), findsOneWidget);
    expect(model.problemsIn('steps[1]', problems), problems);
    expect(model.problemsIn('steps[0]', problems), isEmpty);
    expect(
      model.fieldNamedIn('steps[1].command: no such command'),
      'steps[1].command',
    );
    expect(model.fieldPath('steps[1].command'), 'steps.command');
    final reached = focus.focusField('steps[1].command');
    await tester.pumpAndSettle();
    expect(await reached, isTrue);
    expect(
      tester
          .widget<EditableText>(textIn('steps[1].command'))
          .focusNode
          .hasPrimaryFocus,
      isTrue,
    );
    final entry = focus.focusField('steps[0]');
    await tester.pumpAndSettle();
    expect(await entry, isTrue);
    // The entry is entered at its choice.
    expect(
      find.descendant(
        of: field('steps[0]'),
        matching: find.byElementPredicate(
          (element) => element == FocusManager.instance.primaryFocus?.context,
        ),
        matchRoot: true,
      ),
      findsOneWidget,
    );
  });

  testWidgets('a secret in an arm is one of the entry', (tester) async {
    final schema = _steps({
      'x-variant-tag': 'kind',
      'oneOf': [
        _arm('login', {
          'user': _text,
          'token': {'type': 'string', 'x-sensitive': true},
        }),
      ],
    });
    final m = await show(
      tester,
      schema,
      value: {
        'steps': [
          {'kind': 'login', 'user': 'u', 'token': 'sesame'},
        ],
      },
    );
    expect(find.textContaining('sesame'), findsNothing);
    final slot = m.fields().singleWhere((s) => s.path == 'steps[0].token');
    expect(slot.sensitive, isTrue);
    expect(m.openValue(), {
      'steps': [
        {'kind': 'login', 'user': 'u'},
      ],
    });
    expect((m.value()['steps']! as List).single, {
      'kind': 'login',
      'user': 'u',
      'token': 'sesame',
    });
  });

  testWidgets('a secret a host holds in an arm stays held', (tester) async {
    final m = await show(
      tester,
      _steps({
        'x-variant-tag': 'kind',
        'oneOf': [
          _arm(
            'login',
            {
              'token': {'type': 'string', 'x-sensitive': true},
            },
            required: ['token'],
          ),
        ],
      }),
      value: {
        'steps': [
          {'kind': 'login'},
        ],
      },
      held: ['steps[0].token'],
    );
    expect(m.check(), isEmpty);
    expect(m.value(placeholder: '***'), {
      'steps': [
        {'kind': 'login', 'token': '***'},
      ],
    });
  });

  testWidgets('an entry that may be null need hold no arm', (tester) async {
    final drawn = <String, bool>{};
    final m = await show(
      tester,
      _steps({
        'anyOf': [
          _step(),
          {'type': 'null'},
        ],
      }),
      value: {
        'steps': [null, _run],
      },
      fieldBuilder: (context, slot, standard) {
        drawn[slot.path] = slot.required;
        return standard;
      },
    );
    expect(m.check(), isEmpty);
    expect(drawn['steps[0]'], isFalse);
    expect({for (final s in m.fields()) s.path: s.required}, drawn);
    await _pick(tester, 'steps[1]', 'Not set');
    expect(m.value(), {
      'steps': [null, null],
    });
  });

  testWidgets('a hidden list keeps an untouched secret of an arm', (
    tester,
  ) async {
    final m = await show(
      tester,
      obj({
        'name': _text,
        'steps': {
          'type': 'array',
          'items': {
            'x-variant-tag': 'kind',
            'oneOf': [
              _arm('login', {
                'user': _text,
                'token': {'type': 'string', 'x-sensitive': true},
              }),
            ],
          },
        },
      }),
      form: {
        'fields': {
          'steps': {
            'visibleWhen': {'field': 'name', 'equals': 'show'},
          },
        },
      },
      value: {
        'steps': [
          {'kind': 'login', 'user': 'u', 'token': 'sesame'},
        ],
      },
    );
    expect(m.shownValue(), {
      'steps': [
        {'kind': 'login', 'token': 'sesame'},
      ],
    });
  });

  testWidgets('a deprecated field of an arm holding nothing is not drawn', (
    tester,
  ) async {
    final m = await show(
      tester,
      _steps({
        'x-variant-tag': 'kind',
        'oneOf': [
          _arm('run', {
            'command': _text,
            'old': {'type': 'string', 'deprecated': true},
          }),
        ],
      }),
      value: {
        'steps': [
          {'kind': 'run'},
        ],
      },
    );
    expect(field('steps[0].command'), findsOneWidget);
    expect(field('steps[0].old'), findsNothing);
    expect(_paths(m), ['steps', 'steps[0]', 'steps[0].command']);
  });

  testWidgets('a part is asked for the fields of an arm, not for the entry', (
    tester,
  ) async {
    final asked = <String>{};
    await show(
      tester,
      _steps(),
      value: {
        'steps': [_run],
      },
      partFor: (slot) {
        asked.add(slot.path);
        return null;
      },
    );
    expect(asked, {'steps', 'steps[0].command', 'steps[0].note'});
  });

  testWidgets('a map of variants has an entry for each key', (tester) async {
    final added = <String>[];
    final m = await show(
      tester,
      obj({
        'on': {'type': 'object', 'additionalProperties': _step()},
      }),
      value: {
        'on': {'start': _run},
      },
      onAdded: (path, {required pressed}) => added.add(path),
    );
    expect(field('on[start]'), findsOneWidget);
    expect(field('on[start].command'), findsOneWidget);
    expect(m.fields().map((s) => s.path), [
      'on',
      'on[start]',
      'on[start].command',
      'on[start].note',
    ]);
    expect(m.fields()[1].title, 'Kind');
    expect(m.addToMap('on', 'stop', <String, Object?>{}), isNull);
    await tester.pumpAndSettle();
    expect(m.check().keys, ['on[stop]']);
    await _pick(tester, 'on[stop]', 'wait');
    expect(m.openValue(), {
      'on': {
        'start': _run,
        'stop': {'kind': 'wait'},
      },
    });
    await _press(tester, 'form-remove-on-start');
    expect(m.value(), {
      'on': {
        'stop': {'kind': 'wait'},
      },
    });
  });

  testWidgets('lists and maps within an arm are walked', (tester) async {
    final m = await show(
      tester,
      _steps({
        'x-variant-tag': 'kind',
        'oneOf': [
          _arm('all', {
            'vars': {
              'type': 'array',
              'items': obj({'name': _text}),
            },
            'then': {'type': 'array', 'items': _step()},
          }),
        ],
      }),
      value: {
        'steps': [
          {
            'kind': 'all',
            'vars': [
              {'name': 'a'},
            ],
            'then': [
              {'kind': 'run'},
            ],
          },
        ],
      },
    );
    expect(_paths(m), [
      'steps',
      'steps[0]',
      'steps[0].vars',
      'steps[0].vars[0].name',
      'steps[0].then',
      'steps[0].then[0]',
      'steps[0].then[0].command',
      'steps[0].then[0].note',
    ]);
    expect(field('steps[0].then[0].command'), findsOneWidget);
    expect(m.check().keys, ['steps[0].then[0].command']);
    await _press(tester, 'form-add-steps[0].then');
    expect(m.check().keys, ['steps[0].then[0].command', 'steps[0].then[1]']);
  });

  testWidgets('a list of variants inside a variant field', (tester) async {
    final m = await show(
      tester,
      obj({
        'job': {
          'x-variant-tag': 'kind',
          'oneOf': [
            _arm('many', {
              'steps': {'type': 'array', 'items': _step()},
            }),
          ],
        },
      }),
      value: {
        'job': {
          'kind': 'many',
          'steps': [
            {'kind': 'run'},
          ],
        },
      },
    );
    expect(field('job.steps[0].command'), findsOneWidget);
    expect(m.check().keys, ['job.steps[0].command']);
  });

  testWidgets('an entry no arm matches is kept as it is', (tester) async {
    final odd = [
      {'kind': 'walk', 'pace': 'slow'},
      'text',
    ];
    final m = await show(tester, _steps(), value: {'steps': odd});
    expect(_chosen(tester, 'steps[0]'), isNull);
    expect(_chosen(tester, 'steps[1]'), isNull);
    expect(m.value(), {'steps': odd});
    expect(m.shownValue(), {'steps': odd});
    expect(m.openValue(), {
      'steps': [null, null],
    });
    expect(m.isChanged, isFalse);
  });

  testWidgets('a view of one entry draws it', (tester) async {
    final model = FormModel(
      schema: _steps(),
      value: {
        'steps': [_run, _wait],
      },
    );
    addTearDown(model.dispose);
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(
            child: IntakeFormView(model: model, at: 'steps[1]'),
          ),
        ),
      ),
    );
    expect(_chosen(tester, 'steps[1]'), 1);
    expect(field('steps[1].seconds'), findsOneWidget);
    expect(field('steps[0]'), findsNothing);
    await _pick(tester, 'steps[1]', 'run');
    expect(field('steps[1].command'), findsOneWidget);
  });

  testWidgets('the list fits a small screen', (tester) async {
    final model = FormModel(
      schema: _steps(),
      value: {
        'steps': [_run, _wait, <String, Object?>{}],
      },
    );
    addTearDown(model.dispose);
    tester.view.physicalSize = const Size(320, 480);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(child: IntakeFormView(model: model)),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(field('steps[2]'), findsOneWidget);
    await tester.ensureVisible(field('steps[2]'));
    await tester.pumpAndSettle();
    await _pick(tester, 'steps[2]', 'run');
    expect(tester.takeException(), isNull);
    expect(field('steps[2].command'), findsOneWidget);
  });
}
