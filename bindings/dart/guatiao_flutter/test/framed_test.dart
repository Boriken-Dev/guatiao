// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The app says by the slot which fields its frame draws around.

import 'package:flutter/semantics.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

final _schema = obj({
  'name': {'type': 'string', 'title': 'Name', 'description': 'who'},
  'on': {'type': 'boolean', 'title': 'On'},
  'auth': {
    'title': 'Auth',
    'x-variant-tag': 'kind',
    'oneOf': [
      obj({
        'kind': {'const': 'key'},
      }),
    ],
  },
  'tags': {
    'type': 'array',
    'title': 'Tags',
    'items': {'type': 'string'},
  },
  'servers': {
    'type': 'array',
    'title': 'Servers',
    'items': obj({
      'host': {'type': 'string', 'title': 'Host', 'description': 'where'},
      'tls': {'type': 'boolean', 'title': 'TLS'},
    }),
  },
});

const _value = {
  'servers': [
    {'host': 'a'},
  ],
};

const _plain = ['name', 'on', 'auth', 'tags'];

/// What a screen reader is told of the fields before the list, in order.
List<(String, String)> _heard(WidgetTester tester) {
  final heard = <(String, String)>[];
  bool hear(SemanticsNode node) {
    final data = node.getSemanticsData();
    heard.add((data.label, data.hint));
    node.visitChildren(hear);
    return true;
  }

  hear(tester.getSemantics(find.byType(IntakeFormView)));
  return heard.takeWhile((said) => !said.$1.contains('Servers')).toList();
}

/// The texts drawn at [path].
List<String?> _drawn(WidgetTester tester, String path) => [
  for (final text in tester.widgetList<Text>(
    find.descendant(of: field(path), matching: find.byType(Text)),
  ))
    text.data ?? text.textSpan?.toPlainText(),
];

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('bare entries under the app\'s headings, the rest as usual', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    const notes = {'name': 'a note'};
    const problems = {'name': 'taken', 'on': 'must be on'};
    await show(
      tester,
      _schema,
      value: _value,
      notes: notes,
      problems: problems,
    );
    await tester.pumpAndSettle();
    final usual = {for (final path in _plain) path: _drawn(tester, path)};
    final heard = _heard(tester);
    for (final text in ['Name', 'On', 'Auth', 'Add to Tags']) {
      expect(heard.where((said) => said.$1.contains(text)), isNotEmpty);
    }
    await tester.pumpWidget(const SizedBox());

    await show(
      tester,
      _schema,
      value: _value,
      notes: notes,
      problems: problems,
      framed: (slot) => slot.ownerPath.startsWith('servers['),
      frame: (context, slot, control) => Column(
        children: [
          ExcludeSemantics(child: Text('heading ${slot.path}')),
          control,
        ],
      ),
    );
    await tester.pumpAndSettle();
    for (final path in _plain) {
      expect(_drawn(tester, path), usual[path], reason: path);
      expect(find.text('heading $path'), findsNothing);
    }
    expect(_heard(tester), heard);
    expect(find.text('a note'), findsOneWidget);
    expect(find.text('taken'), findsOneWidget);
    expect(find.text('heading servers'), findsNothing);
    for (final path in ['servers[0].host', 'servers[0].tls']) {
      expect(find.text('heading $path'), findsOneWidget);
    }
    expect(_drawn(tester, 'servers[0].host'), isNot(contains('Host')));
    expect(find.text('where'), findsNothing);
    expect(find.byType(SwitchListTile), findsOneWidget);
    handle.dispose();
  });
}
