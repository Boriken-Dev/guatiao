// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A group that writing into one of its fields made goes out again with the
// last thing in it.

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

const _text = {'type': 'string'};
const _secret = {'type': 'string', 'writeOnly': true};

final _window = {
  ...obj({
    'from': _text,
    'hours': {'type': 'integer'},
    'on': {'type': 'boolean'},
    'mode': {
      'type': 'string',
      'enum': ['a', 'b'],
    },
    'token': _secret,
    'tags': {'type': 'array', 'items': _text},
    'env': {'type': 'object', 'additionalProperties': _text},
    'one': {
      'anyOf': [
        _text,
        {'type': 'array', 'items': _text},
      ],
    },
  }),
  'required': ['from'],
};

final _schema = obj({
  'window': _window,
  'outer': obj({
    'inner': obj({'a': _text, 'b': _text}),
  }),
  'agents': {
    'type': 'array',
    'items': obj({
      'tls': obj({'ca': _text}),
    }),
  },
  'named': {
    'type': 'object',
    'additionalProperties': obj({
      'tls': obj({'ca': _text}),
    }),
  },
});

FormModel _model([Object? value]) {
  final model = FormModel(schema: _schema, value: value);
  addTearDown(model.dispose);
  return model;
}

/// Nothing is there, asked every way, as before anything was typed.
void _untouched(FormModel model, [Object? value = const <String, Object?>{}]) {
  expect(model.value(), value);
  expect(model.openValue(), value);
  expect(model.check(), isEmpty);
  expect(model.isChanged, isFalse);
}

Future<void> _pick(WidgetTester tester, String path, String choice) async {
  await tester.tap(field(path));
  await tester.pumpAndSettle();
  await tester.tap(find.text(choice).last);
  await tester.pumpAndSettle();
}

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('a text typed and emptied leaves no group', (tester) async {
    final model = await show(tester, _schema);
    await tester.enterText(textIn('window.hours'), '3');
    expect(model.check().keys, ['window.from']);
    await tester.enterText(textIn('window.hours'), '');
    await tester.pump();
    _untouched(model);
    // Typed again, it is there again.
    await tester.enterText(textIn('window.hours'), '4');
    expect(model.value(), {
      'window': {'hours': 4},
    });
  });

  testWidgets('a group in a group goes with it, once all are empty', (
    tester,
  ) async {
    final model = await show(tester, _schema);
    await tester.enterText(textIn('outer.inner.a'), 'x');
    await tester.enterText(textIn('outer.inner.b'), 'y');
    await tester.enterText(textIn('outer.inner.a'), '');
    expect(model.value(), {
      'outer': {
        'inner': {'b': 'y'},
      },
    });
    await tester.enterText(textIn('outer.inner.b'), '');
    await tester.pump();
    _untouched(model);
  });

  testWidgets('a group in an entry goes, and the entry stays', (tester) async {
    final value = {
      'agents': [<String, Object?>{}],
      'named': {'k': <String, Object?>{}},
    };
    final model = await show(tester, _schema, value: value);
    for (final path in ['agents[0].tls.ca', 'named[k].tls.ca']) {
      await tester.enterText(textIn(path), 'pem');
      await tester.enterText(textIn(path), '');
      await tester.pump();
      _untouched(model, value);
    }
  });

  testWidgets('a switch or a choice cleared leaves no group', (tester) async {
    final model = await show(tester, _schema, unsetChoice: (_) => true);
    for (final (path, choice) in [('window.on', 'On'), ('window.mode', 'b')]) {
      await _pick(tester, path, choice);
      expect(model.value().keys, ['window']);
      await _pick(tester, path, 'Not set');
      _untouched(model);
    }
    model.setValue('window.on', false);
    model.remove('window.on');
    _untouched(model);
  });

  testWidgets('a secret emptied or cleared leaves no group', (tester) async {
    final model = await show(tester, _schema);
    await tester.enterText(textIn('window.token'), 'hunter2');
    await tester.enterText(textIn('window.token'), '');
    await tester.pump();
    _untouched(model);
    model.setText('window.token', 'hunter2');
    model.clearSecret('window.token');
    _untouched(model);
    model.setText('window.token', 'hunter2');
    expect(model.keepSecret('window.token'), isFalse);
    model.remove('window.token');
    _untouched(model);
  });

  test('a list and a map made in the group go with it', () {
    final model = _model();
    model.addToList('window.tags', 'x');
    model.removeFromList('window.tags', 0);
    _untouched(model);
    expect(model.addTextToList('window.one', 'x'), isNull);
    model.removeFromList('window.one', 0);
    _untouched(model);
    model.addToList('window.one', 'x');
    model.addToList('window.one', 'y');
    model.removeFromList('window.one', 1);
    model.removeFromList('window.one', 0);
    _untouched(model);
    model.addToMap('window.env', 'K', 'v');
    model.removeFromMap('window.env', 'K');
    _untouched(model);
    // Beside something else, an emptied list stays in the group.
    model.setText('window.from', 'now');
    model.addToList('window.tags', 'x');
    model.removeFromList('window.tags', 0);
    expect(model.value(), {
      'window': {'from': 'now', 'tags': <Object?>[]},
    });
    model.remove('window.from');
    model.remove('window.tags');
    _untouched(model);
  });

  test('a group the beginning had, or the app wrote, stays', () {
    final had = _model({'window': <String, Object?>{}});
    had.setText('window.hours', '3');
    had.remove('window.hours');
    expect(had.value(), {'window': <String, Object?>{}});

    final written = _model();
    written.setValue('window', {'hours': 3});
    written.setText('window.hours', '');
    expect(written.value(), {'window': <String, Object?>{}});
    written.setValue('outer.inner', <String, Object?>{});
    written.setText('outer.inner.a', 'x');
    written.setText('outer.inner.a', '');
    expect(written.value()['outer'], {'inner': <String, Object?>{}});
  });

  test('a null the group stood in place of comes back', () {
    final model = _model({'window': null});
    model.setText('window.hours', '3');
    model.setText('window.hours', '');
    _untouched(model, {'window': null});
  });

  test('an entry of a list or a map stays', () {
    final model = _model();
    model.setText('agents[0].tls.ca', 'pem');
    model.setText('agents[0].tls.ca', '');
    model.setText('named[k].tls.ca', 'pem');
    model.setText('named[k].tls.ca', '');
    expect(model.value(), {
      'agents': [<String, Object?>{}],
      'named': {'k': <String, Object?>{}},
    });
    // Added by hand, a group typed into it still goes.
    model.addToList('agents', <String, Object?>{});
    model.setText('agents[1].tls.ca', 'pem');
    model.setText('agents[1].tls.ca', '');
    expect(model.value()['agents'], [<String, Object?>{}, <String, Object?>{}]);
  });

  test('a made group follows its entry', () {
    final model = _model({
      'agents': [<String, Object?>{}, <String, Object?>{}],
    });
    model.setText('agents[1].tls.ca', 'pem');
    model.removeFromList('agents', 0);
    model.setText('agents[0].tls.ca', '');
    expect(model.value(), {
      'agents': [<String, Object?>{}],
    });
  });

  test('text that did not read keeps the group until it is gone', () {
    final model = _model();
    model.setText('window.hours', '3');
    model.setText('window.hours', 'x');
    expect(model.check().keys, containsAll(['window.from', 'window.hours']));
    model.setText('window.hours', '');
    _untouched(model);
  });

  test('a group settled with something in it is one the beginning had', () {
    final model = _model();
    model.setText('window.hours', '3');
    model.settle();
    model.setText('window.hours', '');
    expect(model.value(), {'window': <String, Object?>{}});

    final other = _model();
    other.setText('window.hours', '3');
    // Nothing is at `from`, and `agents` is elsewhere: neither takes it.
    other.settle('window.from');
    other.settle('agents');
    other.setText('window.hours', '');
    _untouched(other);
  });
}
