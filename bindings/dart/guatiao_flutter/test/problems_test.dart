// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter/rendering.dart' show RenderParagraph;
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _text = {'type': 'string'};

final _schema = obj({
  'name': _text,
  'tags': {'type': 'array', 'title': 'Tags', 'items': _text},
  'pins': {
    'type': 'array',
    'items': {'type': 'string', 'writeOnly': true},
  },
  'env': {'type': 'object', 'additionalProperties': _text},
  'groups': {
    'type': 'array',
    'title': 'Groups',
    'items': obj({
      'n': {'type': 'string', 'title': 'N'},
    }),
  },
  'mode': {
    'x-variant-tag': 'kind',
    'oneOf': [
      obj({
        'kind': {'const': 'plain'},
      }),
      obj({
        'kind': {'const': 'keyed'},
        'key': {'type': 'string', 'title': 'Key file'},
      }),
    ],
  },
  'verbose': {'type': 'boolean'},
  'retries': {'type': 'integer', 'title': 'Retries'},
  'tls': obj({
    'port': {'type': 'integer', 'title': 'Port'},
    'ca': _text,
  }),
});

const _form = {
  'fields': {
    'retries': {
      'visibleWhen': {'field': 'verbose', 'equals': true},
    },
    'tls': {
      'form': {
        'fields': {
          'port': {
            'visibleWhen': {'field': 'ca', 'equals': 'x'},
          },
        },
      },
    },
  },
};

/// The problem a field with a title of its own says over what it holds.
Finder _under(String path, String problem) =>
    find.descendant(of: field(path), matching: find.text(problem));

Finder get _top => find.byKey(const Key('form-problems'));

String _topText(WidgetTester tester) => tester.widget<Text>(_top).data!;

/// The error of the box of [path].
String? _error(WidgetTester tester, String path) => tester
    .widget<InputDecorator>(
      find.descendant(
        of: field(path),
        matching: find.byType(InputDecorator),
        matchRoot: true,
      ),
    )
    .decoration
    .errorText;

/// Draws [model] with [problems]; again with another call, the same view.
Future<void> _draw(
  WidgetTester tester,
  FormModel model,
  Map<String, String> problems, {
  Map<String, Map<String, String>> unavailableChoices = const {},
}) async {
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: SingleChildScrollView(
          child: IntakeFormView(
            model: model,
            problems: problems,
            unavailableChoices: unavailableChoices,
          ),
        ),
      ),
    ),
  );
  await tester.pumpAndSettle();
}

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('a list entry with no control says it on the list, after the '
      "list's own", (tester) async {
    await show(
      tester,
      _schema,
      form: _form,
      value: {
        'tags': ['a'],
      },
      problems: {
        'tags[0]': 'too short',
        'tags': 'at most one',
        'tags[7]': 'no such tag',
      },
    );
    expect(
      _under('tags', 'at most one\n1: too short\n8: no such tag'),
      findsOneWidget,
    );
    expect(find.textContaining('too short'), findsOneWidget);
    expect(_top, findsNothing);
  });

  testWidgets('a map key the map lacks is said on the map, by its name', (
    tester,
  ) async {
    await show(
      tester,
      _schema,
      value: {
        'env': {'PATH': '/bin'},
      },
      problems: {'env[GONE]': 'must be set', 'env[PATH]': 'not a folder'},
    );
    expect(_under('env', 'GONE: must be set'), findsOneWidget);
    expect(_error(tester, 'env[PATH]'), 'not a folder');
  });

  testWidgets('an entry past the end and an entry of groups are said on the '
      'list', (tester) async {
    await show(
      tester,
      _schema,
      value: {
        'groups': [
          {'n': 'a'},
        ],
      },
      problems: {
        'groups[4].n': 'taken',
        'groups[0]': 'twice',
        'groups[0].n': 'short',
        'groups[0].ghost': 'no such setting',
      },
    );
    expect(
      _under('groups', '5: N: taken\n1: twice\n1: ghost: no such setting'),
      findsOneWidget,
    );
    expect(_error(tester, 'groups[0].n'), 'short');
  });

  testWidgets("an arm not chosen says its member's problem on the variant", (
    tester,
  ) async {
    await show(
      tester,
      _schema,
      value: {
        'mode': {'kind': 'plain'},
      },
      problems: {'mode.key': 'is needed'},
    );
    expect(_error(tester, 'mode'), 'Key file: is needed');
  });

  testWidgets('a field hidden in a group is said on the group', (tester) async {
    await show(tester, _schema, form: _form, problems: {'tls.port': 'in use'});
    expect(_under('tls', 'Port: in use'), findsOneWidget);
    expect(field('tls.port'), findsNothing);
  });

  testWidgets('with nothing above it drawn it is said at the top, before the '
      'first field, and announced', (tester) async {
    final handle = tester.ensureSemantics();
    await show(
      tester,
      _schema,
      form: _form,
      problems: {
        '': 'the server said no',
        'retries': 'too many',
        'nope': 'unknown setting',
        'a[': 'off the grammar',
      },
    );
    expect(
      _topText(tester),
      'the server said no\nRetries: too many\nnope: unknown setting\n'
      'a[: off the grammar',
    );
    expect(
      tester.getBottomLeft(_top).dy,
      lessThanOrEqualTo(tester.getTopLeft(field('name')).dy),
    );
    expect(
      tester.getSemantics(_top),
      isSemantics(isLiveRegion: true, label: _topText(tester)),
    );
    handle.dispose();
  });

  testWidgets('a problem moves to the control that is drawn for it', (
    tester,
  ) async {
    final model = await show(
      tester,
      _schema,
      form: _form,
      problems: {'retries': 'too many'},
    );
    expect(_topText(tester), 'Retries: too many');
    final name = tester.state(textIn('name'));
    model.setValue('verbose', true);
    await tester.pumpAndSettle();
    expect(_top, findsNothing);
    expect(_error(tester, 'retries'), 'too many');
    expect(tester.state(textIn('name')), same(name));
  });

  testWidgets("the model's own issues with no control are said too", (
    tester,
  ) async {
    final model = await show(
      tester,
      _schema,
      form: _form,
      value: {
        'tags': ['a'],
      },
    );
    model.setText('retries', 'many');
    model.refuse('tags[0]', 'b', 'not yours');
    await tester.pumpAndSettle();
    expect(_topText(tester), 'Retries: A whole number, please.');
    expect(_under('tags', '1: not yours'), findsOneWidget);
  });

  testWidgets('a host problem stands for the issue of the same path', (
    tester,
  ) async {
    final model = FormModel(schema: _schema, form: _form);
    addTearDown(model.dispose);
    model.setText('retries', 'many');
    await _draw(tester, model, {'retries': 'too many'});
    expect(_topText(tester), 'Retries: too many');
  });

  testWidgets('a secret is named by its place and never by what it holds', (
    tester,
  ) async {
    await show(
      tester,
      _schema,
      value: {
        'pins': ['hunter2'],
      },
      problems: {'pins[0]': 'reused', 'pins[5]': 'missing'},
    );
    expect(_under('pins', '1: reused\n6: missing'), findsOneWidget);
    expect(find.textContaining('hunter2'), findsNothing);
  });

  testWidgets('a problem moved up opens the advanced part it lands in', (
    tester,
  ) async {
    await show(
      tester,
      obj({
        'name': _text,
        'tags': {'type': 'array', 'items': _text, 'x-advanced': true},
      }),
      problems: {'tags[3]': 'no such tag'},
    );
    await tester.pumpAndSettle();
    expect(_under('tags', '4: no such tag'), findsOneWidget);
  });

  testWidgets('a dialog group says what has no control on its button', (
    tester,
  ) async {
    await show(
      tester,
      _schema,
      form: {
        'fields': {
          'tls': {'widget': 'dialog'},
        },
      },
      problems: {'tls.ghost': 'no such setting'},
    );
    expect(_under('tls', 'ghost: no such setting'), findsOneWidget);
  });

  testWidgets('a frame and a field builder are given the text', (tester) async {
    final framed = <String, String?>{};
    final built = <String, String?>{};
    await show(
      tester,
      _schema,
      value: {
        'tags': ['a'],
      },
      problems: {'tags': 'at most one', 'tags[1]': 'gone'},
      frame: (context, slot, control) {
        framed[slot.path] = slot.problem;
        return control;
      },
      fieldBuilder: (context, slot, standard) {
        built[slot.path] = slot.problem;
        return standard;
      },
    );
    expect(framed['tags'], 'at most one\n2: gone');
    expect(built['tags'], 'at most one\n2: gone');
  });

  testWidgets('every message on a box is shown, however many', (tester) async {
    final problems = {
      'name': 'its own',
      for (var at = 0; at < 9; at++) 'name[$at]': 'part $at is wrong',
      'env[PATH]': 'its own too',
      for (var at = 0; at < 9; at++) 'env[PATH][$at]': 'piece $at is wrong',
    };
    await show(
      tester,
      _schema,
      value: {
        'env': {'PATH': '/bin'},
      },
      problems: problems,
    );
    for (final path in ['name', 'env[PATH]']) {
      final said = _error(tester, path)!;
      expect(said.split('\n'), hasLength(10), reason: path);
      final paragraph = tester.renderObject<RenderParagraph>(
        find.descendant(of: find.text(said), matching: find.byType(RichText)),
      );
      expect(paragraph.didExceedMaxLines, isFalse, reason: path);
      expect(paragraph.size.height, greaterThan(100), reason: path);
    }
  });

  testWidgets('each kind of control says its own, once', (tester) async {
    final paths = [
      'text',
      'whole',
      'slid',
      'flag',
      'maybe',
      'pick',
      'radio',
      'hinted',
      'blob',
      'token',
      'shown',
      'limit',
      'few',
      'few[0]',
      'login',
      'login.user',
      'mode',
      'mode.kind',
      'mode.key',
      'group',
      'group.n',
      'list',
      'list[0]',
      'groups',
      'groups[0]',
      'groups[0].n',
      'env',
      'env[PATH]',
      'agents',
      'agents[a]',
      'agents[a].n',
      'mixed',
      'kept',
      'waiting',
      'lost',
      'chosen',
      'chosen.n',
      'ghost',
    ];
    const word = {
      'type': 'string',
      'enum': ['a', 'b'],
    };
    final inner = obj({'n': _text});
    await show(
      tester,
      obj({
        'text': _text,
        'whole': {'type': 'integer'},
        'slid': {'type': 'integer', 'minimum': 0, 'maximum': 9},
        'flag': {'type': 'boolean'},
        'maybe': {'type': 'boolean'},
        'pick': word,
        'radio': word,
        'hinted': {
          'type': 'string',
          'examples': ['a'],
        },
        'blob': {'type': 'string', 'contentEncoding': 'base64'},
        'token': {'type': 'string', 'writeOnly': true},
        'shown': {'type': 'string', 'writeOnly': true, 'readOnly': true},
        'limit': {
          'anyOf': [
            {'type': 'integer'},
            {'const': 'none'},
          ],
        },
        'few': {
          'anyOf': [
            _text,
            {'type': 'array', 'items': _text},
          ],
        },
        'login': {
          'anyOf': [
            {'const': 'anonymous'},
            obj({'user': _text}),
          ],
        },
        'mode': {
          'x-variant-tag': 'kind',
          'oneOf': [
            obj({
              'kind': {'const': 'keyed'},
              'key': _text,
            }),
            obj({
              'kind': {'const': 'plain'},
            }),
          ],
        },
        'group': inner,
        'list': {'type': 'array', 'items': _text},
        'groups': {'type': 'array', 'items': inner},
        'env': {'type': 'object', 'additionalProperties': _text},
        'agents': {'type': 'object', 'additionalProperties': inner},
        'mixed': {
          'anyOf': [
            {'type': 'object', 'additionalProperties': _text},
            {'type': 'array', 'items': _text},
          ],
        },
        'kept': inner,
        'waiting': {'type': 'object'},
        'lost': {'type': 'object'},
        'chosen': {'type': 'object'},
      }),
      form: {
        'fields': {
          'slid': {'widget': 'slider'},
          'radio': {'widget': 'radio'},
        },
      },
      unsetChoice: (_) => true,
      value: {
        'flag': true,
        'few': ['x'],
        'login': {'user': 'u'},
        'mode': {'kind': 'keyed'},
        'list': ['x'],
        'groups': [<String, Object?>{}],
        'env': {'PATH': '/bin'},
        'agents': {'a': <String, Object?>{}},
        'mixed': ['x'],
      },
      held: ['kept'],
      partFor: (field) => switch (field.path) {
        'waiting' => const FormPartPending('w'),
        'lost' => const FormPartUnknown('l', 'gone'),
        'chosen' => FormPartReady('c', schema: inner),
        _ => null,
      },
      problems: {for (final path in paths) path: '<$path>'},
    );
    await tester.pumpAndSettle();
    for (final path in paths) {
      expect(find.textContaining('<$path>'), findsOneWidget, reason: path);
    }
    // And each with a control of its own says only its own there.
    for (final path in ['text', 'env[PATH]', 'group.n', 'agents[a].n']) {
      expect(_error(tester, path), '<$path>', reason: path);
    }
  });

  testWidgets('a problem stays beside a refused choice typed in', (
    tester,
  ) async {
    final model = FormModel(
      schema: obj({
        'host': {
          'type': 'string',
          'examples': ['a.example', 'b.example'],
        },
      }),
    );
    addTearDown(model.dispose);
    const unavailable = {
      'host': {'b.example': 'no licence'},
    };
    await _draw(tester, model, const {}, unavailableChoices: unavailable);
    await tester.enterText(textIn('host'), 'b.example');
    await tester.pumpAndSettle();
    await _draw(tester, model, {
      'host': 'is wrong',
      'host[0]': 'not reachable',
    }, unavailableChoices: unavailable);
    expect(_error(tester, 'host'), 'is wrong\n1: not reachable\nno licence');
  });

  testWidgets('the words name the entry and the member', (tester) async {
    await show(
      tester,
      _schema,
      words: const _Words(),
      problems: {'groups[1].n': 'taken', 'nope': 'unknown'},
    );
    expect(_under('groups', 'row 2 > field N > taken'), findsOneWidget);
    expect(_topText(tester), 'field nope > unknown');
  });

  testWidgets('going to a problem with no control of its own answers false', (
    tester,
  ) async {
    final model = FormModel(schema: _schema);
    addTearDown(model.dispose);
    final focus = FormFocusController();
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(
            child: IntakeFormView(
              model: model,
              focusController: focus,
              problems: const {'env[GONE]': 'must be set'},
            ),
          ),
        ),
      ),
    );
    final reached = focus.focusField('env[GONE]');
    await tester.pumpAndSettle();
    expect(await reached, isFalse);
  });

  testWidgets('a held entry of a map of groups says its own once, and is '
      'gone to', (tester) async {
    final model = FormModel(
      schema: obj({
        'agents': {
          'type': 'object',
          'additionalProperties': obj({'name': _text}),
        },
      }),
      held: ['agents[a]'],
    );
    addTearDown(model.dispose);
    final focus = FormFocusController();
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SingleChildScrollView(
            child: IntakeFormView(
              model: model,
              focusController: focus,
              problems: const {'agents[a].name': 'taken'},
            ),
          ),
        ),
      ),
    );
    expect(find.textContaining('taken'), findsOneWidget);
    expect(_error(tester, 'agents[a].name'), 'taken');
    final reached = focus.focusField('agents[a].name');
    await tester.pumpAndSettle();
    expect(await reached, isTrue);
  });

  testWidgets('a member of a group holding something else says its own once', (
    tester,
  ) async {
    await show(
      tester,
      _schema,
      value: {'tls': 'oops'},
      problems: {'tls.ca': 'unreadable'},
    );
    expect(find.textContaining('unreadable'), findsOneWidget);
    expect(_error(tester, 'tls.ca'), 'unreadable');
  });
}

class _Words extends FormWords {
  const _Words();

  @override
  String entryProblem(int position, String message) =>
      'row $position > $message';

  @override
  String namedProblem(String name, String message) => 'field $name > $message';
}
