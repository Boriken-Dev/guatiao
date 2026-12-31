// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The places a path is in, each one a view draws.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _text = {'type': 'string'};

final _schema = {
  ...obj({
    'name': _text,
    'agents': {
      'type': 'array',
      'items': {r'$ref': r'#/$defs/agent'},
    },
    'tags': {'type': 'array', 'items': _text},
    'tls': obj({'ca': _text}),
    'rule': {
      'x-variant-tag': 'kind',
      'oneOf': [
        obj({
          'kind': {'const': 'host'},
          'at': obj({'host': _text}),
        }),
      ],
    },
    'settings': {'type': 'object', 'format': 'part'},
  }),
  r'$defs': {
    'agent': obj({
      'name': _text,
      'env': {'type': 'object', 'additionalProperties': _text},
    }),
  },
};

FormModel _model() {
  final model = FormModel(
    schema: _schema,
    value: {
      'agents': [
        {
          'name': 'one',
          'env': {'PATH': '/bin', 'a b': 'c'},
        },
      ],
      'tags': ['x'],
      'rule': {'kind': 'host'},
    },
    partFor: (field) => field.schema.format == 'part'
        ? FormPartReady('p', schema: obj({'inner': obj({'key': _text})}))
        : null,
  );
  addTearDown(model.close);
  return model;
}

/// Each place as its path, an entry's marked with `*`.
List<String> _places(FormModel model, String path) => [
  for (final place in model.placesTo(path))
    '${place.path}${place.isEntry ? '*' : ''}',
];

void main() {
  setUpAll(setUpGuatiao);

  test('placesTo goes through groups, lists, maps and entries', () {
    final model = _model();
    expect(_places(model, ''), isEmpty);
    expect(_places(model, 'name'), isEmpty);
    expect(_places(model, 'tls.ca'), ['tls']);
    expect(_places(model, 'tls'), ['tls']);
    expect(_places(model, 'agents'), ['agents']);
    expect(_places(model, 'agents[0]'), ['agents', 'agents[0]*']);
    expect(_places(model, 'agents[0].name'), ['agents', 'agents[0]*']);
    // An entry of a map of values is drawn; one of a list of values is not.
    expect(_places(model, 'agents[0].env[PATH]'), [
      'agents',
      'agents[0]*',
      'agents[0].env',
      'agents[0].env[PATH]*',
    ]);
    expect(_places(model, 'tags[0]'), ['tags']);
    // A variant's arm, and a part's schema.
    expect(_places(model, 'rule.at.host'), ['rule', 'rule.at']);
    expect(_places(model, 'settings.inner.key'), [
      'settings',
      'settings.inner',
    ]);
    // Spelled as the form spells it, whichever way it is written.
    expect(_places(model, '["tls"].ca'), ['tls']);
    expect(_places(model, 'agents[0].env["a b"]'), [
      'agents',
      'agents[0]*',
      'agents[0].env',
      'agents[0].env[a b]*',
    ]);
  });

  test('placesTo ends with what stands', () {
    final model = _model();
    expect(_places(model, 'agents[4].name'), ['agents']);
    expect(_places(model, 'agents[0].env[HOME].more'), [
      'agents',
      'agents[0]*',
      'agents[0].env',
    ]);
    expect(_places(model, 'nowhere.at.all'), isEmpty);
    expect(_places(model, 'name.more'), isEmpty);
    expect(() => model.placesTo('agents['), throwsFormatException);
    expect(() => model.placesTo('tls..ca'), throwsFormatException);
  });

  testWidgets('a view draws each place', (tester) async {
    final model = _model();
    for (final path in [
      'agents[0].env[PATH]',
      'rule.at.host',
      'settings.inner.key',
    ]) {
      for (final place in model.placesTo(path)) {
        await tester.pumpWidget(
          MaterialApp(
            home: Scaffold(
              body: SingleChildScrollView(
                child: IntakeFormView(model: model, at: place.path),
              ),
            ),
          ),
        );
        expect(find.byType(EditableText), findsWidgets, reason: place.path);
      }
    }
  });
}
