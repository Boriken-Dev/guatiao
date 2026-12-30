// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Going to a field: folds open, it scrolls into view and takes the focus.
import 'dart:ui' show Tristate;

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const target = 'panel.agents[0].name';
const mapTarget = 'env["a[b]"]';

/// The value is what `panel` has by default, so it begins folded.
Map<String, Object?> get schema => obj({
  'first': {'type': 'string'},
  for (var at = 0; at < 15; at++) 'extra$at': {'type': 'string'},
  'panel': {
    ...obj({
      'agents': {
        'type': 'array',
        'default': [
          {'name': 'Agent'},
        ],
        'items': obj({
          'name': {'type': 'string', 'default': 'Agent', 'x-advanced': true},
          'code': {'type': 'integer', 'x-advanced': true},
        }),
      },
    }),
    'x-advanced': true,
  },
  'env': {
    'type': 'object',
    'additionalProperties': {'type': 'string'},
  },
  'tags': {
    'type': 'array',
    'items': {'type': 'string'},
  },
  'login': obj({
    'user': {'type': 'string'},
    'pass': {'type': 'string'},
  }),
  'unset': obj({
    'inner': {'type': 'string'},
  }),
  'auth': {
    'type': 'object',
    'x-variant-tag': 'kind',
    'oneOf': [
      obj({
        'kind': {'const': 'token'},
        'token': {'type': 'string'},
      }),
    ],
  },
  'hidden': {'type': 'string'},
});

final form = {
  'fields': {
    'login': {'widget': 'dialog'},
    'hidden': {
      'visibleWhen': {'field': 'first', 'equals': 'reveal'},
    },
  },
};

FormModel model() {
  final model = FormModel(
    schema: schema,
    form: form,
    value: {
      'panel': {
        'agents': [
          {'name': 'Agent'},
        ],
      },
      'env': {'a[b]': 'value'},
      'tags': ['one'],
      'auth': {'kind': 'token'},
    },
  );
  addTearDown(model.dispose);
  return model;
}

Widget page(Widget view) => MaterialApp(
  home: Scaffold(body: SingleChildScrollView(child: view)),
);

EditableText box(WidgetTester tester, Finder within) => tester.widget(
  find.descendant(of: within, matching: find.byType(EditableText)),
);

bool focused(WidgetTester tester, String path) =>
    box(tester, field(path)).focusNode.hasPrimaryFocus;

/// Whether what has the focus is, or is in, what [finder] finds.
bool focusIn(Finder finder) {
  final at = FocusManager.instance.primaryFocus?.context;
  if (at == null) return false;
  final found = finder.evaluate().toSet();
  var inside = found.contains(at);
  at.visitAncestorElements((above) {
    inside = inside || found.contains(above);
    return !inside;
  });
  return inside;
}

/// Whether what has the focus is around what [finder] finds.
bool holdsFocus(Finder finder) {
  final at = FocusManager.instance.primaryFocus?.context;
  var around = false;
  finder.evaluate().single.visitAncestorElements((above) {
    around = above == at;
    return !around;
  });
  return around;
}

void main() {
  setUpAll(setUpGuatiao);

  Future<(FormModel, FormFocusController)> open(
    WidgetTester tester, {
    String? initial,
    ValueChanged<bool>? onResult,
    EntryBuilder? entryBuilder,
    FieldFrame? frame,
  }) async {
    final held = model();
    final focus = FormFocusController();
    await tester.pumpWidget(
      page(
        IntakeFormView(
          model: held,
          focusController: focus,
          initialFocusPath: initial,
          onInitialFocusResult: onResult,
          entryBuilder: entryBuilder,
          frame: frame,
        ),
      ),
    );
    await tester.pumpAndSettle();
    return (held, focus);
  }

  Future<bool> go(
    WidgetTester tester,
    FormFocusController focus,
    String path,
  ) async {
    final moved = focus.focusField(path);
    await tester.pumpAndSettle();
    return moved;
  }

  testWidgets('opening focuses a member inside two folds and a list', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    bool? reached;
    final (held, _) = await open(
      tester,
      initial: target,
      onResult: (focused) => reached = focused,
    );
    expect(reached, isTrue);
    expect(focused(tester, target), isTrue);
    expect(textIn(target).hitTestable(), findsOneWidget);
    expect(
      tester
          .getSemantics(textIn(target))
          .getSemanticsData()
          .flagsCollection
          .isFocused,
      Tristate.isTrue,
    );

    tester.testTextInput.enterText('Renamed');
    await tester.pumpAndSettle();
    expect(held.read(target), 'Renamed');
    await tester.sendKeyEvent(LogicalKeyboardKey.tab);
    await tester.pumpAndSettle();
    expect(focused(tester, target), isFalse);

    await tester.ensureVisible(textIn('first'));
    await tester.tap(textIn('first'));
    await tester.pumpAndSettle();
    held.setValue(mapTarget, 'changed');
    await tester.pumpAndSettle();
    expect(focused(tester, 'first'), isTrue, reason: 'it moves once');
    semantics.dispose();
  });

  testWidgets('a later request focuses a quoted map entry', (tester) async {
    final (_, focus) = await open(tester);
    expect(await go(tester, focus, mapTarget), isTrue);
    expect(focused(tester, mapTarget), isTrue);
    expect(textIn(mapTarget).hitTestable(), findsOneWidget);
  });

  testWidgets('a field not drawn changes nothing and says so', (tester) async {
    bool? reached;
    final (_, focus) = await open(
      tester,
      initial: 'hidden',
      onResult: (focused) => reached = focused,
    );
    expect(reached, isFalse);
    await tester.tap(textIn('first'));
    await tester.pumpAndSettle();
    for (final path in [
      'hidden',
      'missing',
      'panel.agents[0].missing',
      'panel.agents[1].name',
      'first[0]',
      'env.nothing',
      'tags[',
      '',
    ]) {
      expect(await go(tester, focus, path), isFalse, reason: path);
      expect(focused(tester, 'first'), isTrue, reason: path);
      expect(textIn(target), findsNothing, reason: path);
      expect(find.byType(AlertDialog), findsNothing, reason: path);
    }
  });

  testWidgets('a list goes to its add box, an entry to itself', (tester) async {
    final (_, focus) = await open(tester);
    expect(await go(tester, focus, 'tags'), isTrue);
    expect(focusIn(find.byKey(const Key('form-add-tags'))), isTrue);
    expect(await go(tester, focus, 'tags[0]'), isTrue);
    // The entry itself, not the button that takes it out.
    expect(holdsFocus(find.byKey(const Key('form-entry-tags-0'))), isTrue);
    expect(await go(tester, focus, 'env'), isTrue);
    expect(focusIn(find.byKey(const Key('form-add-env'))), isTrue);
    expect(await go(tester, focus, 'panel.agents[0]'), isTrue);
    expect(
      holdsFocus(find.byKey(const Key('form-remove-panel.agents-0'))),
      isTrue,
    );
  });

  testWidgets('a variant goes to its choice, its member to the member', (
    tester,
  ) async {
    final (_, focus) = await open(tester);
    expect(await go(tester, focus, 'auth.token'), isTrue);
    expect(focused(tester, 'auth.token'), isTrue);
    expect(await go(tester, focus, 'auth'), isTrue);
    expect(focusIn(field('auth')), isTrue);
    expect(focusIn(field('auth.token')), isFalse);
  });

  testWidgets('a member of a group not set yet is reached', (tester) async {
    final (_, focus) = await open(tester);
    expect(await go(tester, focus, 'unset.inner'), isTrue);
    expect(focused(tester, 'unset.inner'), isTrue);
  });

  testWidgets('a field in a window of its own opens the window', (
    tester,
  ) async {
    final (held, focus) = await open(tester);
    expect(await go(tester, focus, 'login'), isTrue);
    expect(find.byType(AlertDialog), findsNothing);
    expect(focusIn(find.byKey(const Key('form-open-login'))), isTrue);
    expect(await go(tester, focus, 'login.pass'), isTrue);
    expect(find.byType(AlertDialog), findsOneWidget);
    expect(focused(tester, 'login.pass'), isTrue);
    tester.testTextInput.enterText('typed');
    await tester.pump();
    expect(held.read('login.pass'), 'typed');
  });

  testWidgets('an entry the app folds opens when it is sought', (tester) async {
    final (_, focus) = await open(
      tester,
      entryBuilder: (context, entry, standard) => _Fold(entry, standard),
    );
    expect(await go(tester, focus, target), isTrue);
    expect(focused(tester, target), isTrue);
    expect(textIn(target).hitTestable(), findsOneWidget);
  });

  testWidgets('an entry an app never opens is reported unreached', (
    tester,
  ) async {
    final (_, focus) = await open(
      tester,
      entryBuilder: (context, entry, standard) => const Text('closed'),
    );
    expect(await go(tester, focus, target), isFalse);
  });

  testWidgets('a button the app frames a field with is passed over', (
    tester,
  ) async {
    final (_, focus) = await open(
      tester,
      frame: (context, slot, control) => Column(
        children: [
          TextButton(onPressed: () {}, child: Text('about ${slot.path}')),
          control,
        ],
      ),
    );
    expect(await go(tester, focus, 'first'), isTrue);
    expect(focused(tester, 'first'), isTrue);
  });

  testWidgets('a pushed page opens at its field', (tester) async {
    final held = model();
    final navigator = GlobalKey<NavigatorState>();
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: navigator,
        home: const Scaffold(body: TextField(autofocus: true)),
      ),
    );
    await tester.pumpAndSettle();
    tester.testTextInput.enterText('before');
    bool? reached;
    navigator.currentState!.push(
      MaterialPageRoute<void>(
        builder: (context) => Scaffold(
          body: SingleChildScrollView(
            child: IntakeFormView(
              model: held,
              initialFocusPath: target,
              onInitialFocusResult: (focused) => reached = focused,
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(reached, isTrue);
    expect(focused(tester, target), isTrue);
  });

  testWidgets('opening takes the focus from no one typing', (tester) async {
    final held = model();
    bool? reached;
    await tester.pumpWidget(
      page(
        Column(
          children: [
            const TextField(key: Key('other'), autofocus: true),
            IntakeFormView(
              model: held,
              initialFocusPath: target,
              onInitialFocusResult: (focused) => reached = focused,
            ),
          ],
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(reached, isFalse);
    expect(
      box(tester, find.byKey(const Key('other'))).focusNode.hasFocus,
      true,
    );
    expect(textIn(target), findsNothing);
  });

  testWidgets('a window opened from a typed add box is reached, and adds it', (
    tester,
  ) async {
    final (held, focus) = await open(tester);
    await tester.enterText(
      find.descendant(
        of: find.byKey(const Key('form-add-tags')),
        matching: find.byType(EditableText),
      ),
      'two',
    );
    await tester.pump();
    expect(await go(tester, focus, 'login.pass'), isTrue);
    expect(find.byType(AlertDialog), findsOneWidget);
    expect(focused(tester, 'login.pass'), isTrue);
    expect(held.read('tags'), ['one', 'two']);
  });

  testWidgets('typing during a move stops it', (tester) async {
    final (held, focus) = await open(tester);
    await tester.tap(textIn('first'));
    await tester.pumpAndSettle();
    final moved = focus.focusField(target);
    await tester.pump();
    tester.testTextInput.enterText('more');
    await tester.pumpAndSettle();
    expect(await moved, isFalse);
    expect(focused(tester, 'first'), isTrue);
    expect(held.read('first'), 'more');
  });

  testWidgets('a rebuild neither moves the focus nor loses the folds', (
    tester,
  ) async {
    final held = model();
    Widget view(String? initial) =>
        page(IntakeFormView(model: held, initialFocusPath: initial));
    await tester.pumpWidget(view(target));
    await tester.pumpAndSettle();
    expect(focused(tester, target), isTrue);
    await tester.ensureVisible(textIn('first'));
    await tester.tap(textIn('first'));
    await tester.pumpAndSettle();
    for (final initial in [target, null, 'first']) {
      await tester.pumpWidget(view(initial));
      await tester.pumpAndSettle();
      expect(focused(tester, 'first'), isTrue, reason: '$initial');
      expect(textIn(target), findsOneWidget, reason: '$initial');
    }
  });

  testWidgets('a problem mended where it was gone to keeps the field', (
    tester,
  ) async {
    final (held, focus) = await open(tester);
    const code = 'panel.agents[0].code';
    held.setText(code, 'x');
    expect(held.check().keys, contains(code));
    await tester.pumpAndSettle();
    expect(await go(tester, focus, code), isTrue);
    expect(focused(tester, code), isTrue);
    tester.testTextInput.enterText('7');
    await tester.pumpAndSettle();
    expect(held.check(), isEmpty);
    expect(focused(tester, code), isTrue);
    expect(held.read(code), 7);
  });
}

/// An app's own folding of an entry, opened when the form seeks it.
class _Fold extends StatefulWidget {
  const _Fold(this.entry, this.standard);

  final FormEntrySlot entry;
  final Widget standard;

  @override
  State<_Fold> createState() => _FoldState();
}

class _FoldState extends State<_Fold> {
  late var _open = widget.entry.sought;

  @override
  void didUpdateWidget(covariant _Fold oldWidget) {
    super.didUpdateWidget(oldWidget);
    _open = _open || widget.entry.sought;
  }

  @override
  Widget build(BuildContext context) => _open
      ? widget.standard
      : TextButton(
          onPressed: () => setState(() => _open = true),
          child: Text('open ${widget.entry.path}'),
        );
}
