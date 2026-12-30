// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const _text = {'type': 'string'};
const _secret = {'type': 'string', 'writeOnly': true};

final _schema = obj({
  'name': _text,
  'other': _text,
  'on': {'type': 'boolean'},
  'retries': {'type': 'number'},
  'token': _secret,
  'code': {'type': 'integer', 'writeOnly': true},
  'tags': {'type': 'array', 'items': _text},
  'pins': {'type': 'array', 'items': _secret},
  'env': {'type': 'object', 'additionalProperties': _text},
  'keys': {'type': 'object', 'additionalProperties': _secret},
  'groups': {
    'type': 'array',
    'items': obj({'n': _text, 'key': _secret}),
  },
  'named': {
    'type': 'object',
    'additionalProperties': obj({'n': _text}),
  },
  'auth': {
    'anyOf': [
      {
        'type': 'string',
        'enum': ['none'],
      },
      obj({'user': _text, 'password': _secret}),
    ],
  },
  'tls': obj({'ca': _text}),
});

FormModel _model({
  Map<String, Object?>? schema,
  Map<String, Object?>? form,
  Object? value,
  List<String> held = const [],
  PartFor? partFor,
}) {
  final model = FormModel(
    schema: schema ?? _schema,
    form: form,
    value: value,
    held: held,
    partFor: partFor,
  );
  addTearDown(model.dispose);
  return model;
}

Map<String, Object?> _stored() => {
  'name': 'a',
  'retries': 1.5,
  'token': 'hunter2',
  'tags': ['x', 'y'],
  'pins': ['1111', '2222'],
  'env': {'PATH': '/bin'},
  'keys': {'a': 'sk-a'},
  'groups': [
    {'n': 'a', 'key': 'k-a'},
    {'n': 'b'},
  ],
  'auth': {'user': 'ana', 'password': 'pw-1'},
};

/// Does [change], which must count, then [back], after which nothing must.
void _takenBack(FormModel model, void Function() change, void Function() back) {
  change();
  expect(model.isChanged, isTrue);
  back();
  expect(model.isChanged, isFalse);
}

void main() {
  setUpAll(setUpGuatiao);

  test(
    'nothing is changed as a form opens, and a change taken back is none',
    () {
      final m = _model(value: _stored());
      expect(m.isChanged, isFalse);
      _takenBack(m, () => m.setText('name', 'b'), () => m.setText('name', 'a'));
      _takenBack(m, () => m.setValue('on', false), () => m.remove('on'));
      _takenBack(
        m,
        () => m.setText('retries', '2'),
        () => m.setText('retries', '1.50'),
      );
      _takenBack(
        m,
        () => m.setText('retries', '1.5x'),
        () => m.setText('retries', '15e-1'),
      );
      _takenBack(
        m,
        () => m.addToList('tags', 'z'),
        () => m.removeFromList('tags', 2),
      );
      _takenBack(
        m,
        () => m.moveInList('tags', 0, 1),
        () => m.moveInList('tags', 0, 1),
      );
      _takenBack(
        m,
        () => m.addToMap('env', 'HOME', '/root'),
        () => m.removeFromMap('env', 'HOME'),
      );
      _takenBack(m, () => m.setText('tls.ca', 'pem'), () => m.remove('tls.ca'));
      // An entry of a map is there though it holds nothing.
      _takenBack(
        m,
        () => m.addToMap('named', 'first', <String, Object?>{}),
        () => m.removeFromMap('named', 'first'),
      );
    },
  );

  test('a secret left alone is no change, and one written or cleared is, '
      'whatever its text', () {
    final m = _model(value: _stored());
    _takenBack(
      m,
      () => m.setText('token', 'hunter2'),
      () => m.keepSecret('token'),
    );
    _takenBack(m, () => m.clearSecret('token'), () => m.keepSecret('token'));
    _takenBack(
      m,
      () => m.setValue('token', 'hunter2'),
      () => m.keepSecret('token'),
    );
  });

  test('a secret typed where there was none, then emptied, is none', () {
    final m = _model(value: {'name': 'a'});
    _takenBack(m, () => m.setText('token', 'x'), () => m.remove('token'));
    _takenBack(m, () => m.setText('code', 'x'), () => m.remove('code'));
  });

  test(
    'a held secret left alone is no change, and one typed or cleared is',
    () {
      final m = _model(value: {'name': 'a'}, held: ['token', 'pins[0]']);
      expect(m.isChanged, isFalse);
      for (final path in ['token', 'pins[0]']) {
        _takenBack(m, () => m.setText(path, 'x'), () => m.keepSecret(path));
        _takenBack(m, () => m.clearSecret(path), () => m.keepSecret(path));
      }
    },
  );

  test('a secret in a list, a map or an arm counts the same', () {
    final m = _model(value: _stored());
    for (final path in [
      'pins[1]',
      'keys[a]',
      'groups[0].key',
      'auth.password',
    ]) {
      final was = m.read(path) as String;
      _takenBack(m, () => m.setText(path, was), () => m.keepSecret(path));
    }
    _takenBack(
      m,
      () => m.addToList('pins', '3333'),
      () => m.removeFromList('pins', 2),
    );
    _takenBack(
      m,
      () => m.addToMap('keys', 'b', 'sk-b'),
      () => m.removeFromMap('keys', 'b'),
    );
  });

  test('a secret moved or removed with its entry counts', () {
    final m = _model(value: _stored());
    _takenBack(
      m,
      () => m.moveInList('pins', 0, 1),
      () => m.moveInList('pins', 0, 1),
    );
    _takenBack(
      m,
      () => m.moveInList('groups', 0, 1),
      () => m.moveInList('groups', 0, 1),
    );
    m.removeFromList('pins', 0);
    expect(m.isChanged, isTrue);
    m.settle();
    m.removeFromList('groups', 0);
    expect(m.isChanged, isTrue);
    m.settle();
    m.removeFromMap('keys', 'a');
    expect(m.isChanged, isTrue);
  });

  test('settle makes what is held the beginning, and tells', () {
    final m = _model(value: _stored());
    var told = 0;
    m.addListener(() => told += 1);
    m.setText('name', 'b');
    told = 0;
    m.settle();
    expect(told, 1);
    expect(m.isChanged, isFalse);
    m.setText('name', 'a');
    expect(m.isChanged, isTrue);
    m.setText('name', 'b');
    expect(m.isChanged, isFalse);
  });

  test('settle at a path takes what is there and no more', () {
    final m = _model(value: _stored());
    m.setText('name', 'b');
    m.setText('other', 'c');
    m.settle('name');
    expect(m.isChanged, isTrue);
    m.remove('other');
    expect(m.isChanged, isFalse);

    m.setText('env[PATH]', '/sbin');
    m.setText('env[HOME]', '/root');
    // A map's entry may be written as a member.
    m.settle('env.PATH');
    expect(m.isChanged, isTrue);
    m.remove('env[HOME]');
    expect(m.isChanged, isFalse);

    m.setText('groups[1].n', 'z');
    m.setText('groups[0].n', 'y');
    m.settle('groups[1]');
    expect(m.isChanged, isTrue);
    m.setText('groups[0].n', 'a');
    expect(m.isChanged, isFalse);

    m.addToList('tags', 'z');
    m.settle('tags[2]');
    expect(m.isChanged, isFalse);
    m.removeFromList('tags', 2);
    expect(m.isChanged, isTrue);
    m.settle('tags[2]');
    expect(m.isChanged, isFalse);
  });

  test('settle inside an entry the beginning lacks takes nothing', () {
    final m = _model(value: _stored());
    var told = 0;
    void expectNothing(String path) {
      final before = m.debugBeginning;
      final heard = told;
      m.settle(path);
      expect(m.debugBeginning, before, reason: path);
      expect(told, heard, reason: path);
      expect(m.isChanged, isTrue, reason: path);
    }

    m.addListener(() => told++);
    m.addToList('groups', {'n': 'new', 'key': 'k'});
    expectNothing('groups[2].n');
    expectNothing('groups[2].key');
    m.setText('named[x].n', 'typed');
    expectNothing('named[x].n');
    expectNothing('named.x.n');
    // Nor one that is not there now.
    expectNothing('groups[7].n');
    expectNothing('named[gone].n');

    // An entry moved is the one the beginning has.
    m.setText('groups[1].n', 'c');
    m.removeFromList('groups', 0);
    m.settle('groups[0].n');
    m.settle('groups[1].n');
    expect(m.isChanged, isTrue);
    // Its own path, its list or map, an owner: each takes it.
    m.settle('groups[1]');
    m.settle('named[x]');
    m.settle('groups');
    expect(m.isChanged, isFalse);

    m.addToList('groups', {'n': 'new'});
    m.setText('named[y].n', 'z');
    m.settle('groups');
    m.settle('named');
    expect(m.isChanged, isFalse);
    m.setText('named[z].n', 'z');
    m.settle();
    expect(m.isChanged, isFalse);
  });

  test('settle refuses a path off the grammar', () {
    final m = _model();
    expect(() => m.settle('a['), throwsFormatException);
  });

  test('after settle, keepSecret keeps what was held then', () {
    final m = _model(value: _stored());
    m.setText('token', 'saved');
    m.clearSecret('pins[0]');
    m.settle();
    expect(m.isSecretCleared('pins[0]'), isFalse);
    m.setText('token', 'typed');
    expect(m.keepSecret('token'), isTrue);
    expect(m.read('token'), 'saved');
    expect(m.isChanged, isFalse);
    m.clearSecret('token');
    expect(m.keepSecret('token'), isTrue);
    expect(m.read('token'), 'saved');
    expect(m.isChanged, isFalse);
  });

  test('after settle, a held secret written is kept as written', () {
    final m = _model(value: {'name': 'a'}, held: ['token', 'code']);
    m.setText('token', 'saved');
    m.clearSecret('code');
    m.settle();
    expect(m.isChanged, isFalse);
    expect(m.isSecretCleared('code'), isFalse);
    expect(m.value(placeholder: '*'), {'name': 'a', 'token': 'saved'});
    m.setText('token', 'typed');
    expect(m.isChanged, isTrue);
    m.keepSecret('token');
    expect(m.value(placeholder: '*'), {'name': 'a', 'token': 'saved'});
    expect(m.isChanged, isFalse);
  });

  test('a secret written and settled stays though its field is hidden', () {
    final m = _model(
      schema: obj({'on': _text, 'token': _secret}),
      form: {
        'fields': {
          'token': {
            'visibleWhen': {'field': 'on', 'equals': 'yes'},
          },
        },
      },
      value: {'on': 'yes'},
    );
    m.setText('token', 'saved');
    m.settle();
    m.setText('on', 'no');
    expect(m.shownValue(), {'on': 'no', 'token': 'saved'});
  });

  test('what is kept of the beginning holds no secret', () {
    final m = _model(
      value: {
        ..._stored(),
        'auth': {'user': 'ana', 'password': 'pw-1'},
      },
      held: ['code'],
    );
    m.setText('token', 'typed-token');
    m.setText('pins[0]', 'typed-pin');
    m.settle();
    m.setText('code', 'typed-code');
    m.settle();
    final kept = m.debugBeginning;
    expect(kept, contains('/bin'));
    for (final secret in [
      'typed-token',
      'typed-pin',
      '2222',
      'sk-a',
      'k-a',
      'pw-1',
      'typed-code',
    ]) {
      expect(kept, isNot(contains(secret)));
    }
  });

  test('nothing undeclared is kept as text where a part may keep it', () {
    final m = _model(
      schema: obj({'provider': _text}),
      value: {'provider': '', 'apiKey': 'sk-live'},
      partFor: (field) => null,
    );
    expect(m.debugBeginning, isNot(contains('sk-live')));
    expect(m.isChanged, isFalse);
  });

  test('a part that comes to be read is no change', () {
    var ready = false;
    final part = obj({'url': _text, 'key': _secret});
    final m = _model(
      schema: obj({
        'settings': {'type': 'object'},
      }),
      value: {
        'settings': {'url': 'x', 'key': 'hunter2'},
      },
      partFor: (field) => field.path != 'settings'
          ? null
          : ready
          ? FormPartReady('a', schema: part, held: const ['other'])
          : const FormPartPending('a'),
    );
    expect(m.isChanged, isFalse);
    ready = true;
    m.partsChanged();
    expect(m.isChanged, isFalse);
    expect(m.debugBeginning, isNot(contains('hunter2')));
    _takenBack(
      m,
      () => m.setText('settings.url', 'y'),
      () => m.setText('settings.url', 'x'),
    );
    m.setText('settings.url', 'y');
    m.settle('settings.url');
    expect(m.isChanged, isFalse);
  });

  testWidgets('it outlives the view, and a box not yet added does not count', (
    tester,
  ) async {
    final m = await show(tester, _schema, value: _stored());
    await tester.enterText(textIn('tags'), 'unadded');
    expect(m.pendingEntries, ['tags']);
    expect(m.isChanged, isFalse);
    await tester.enterText(textIn('name'), 'b');
    await tester.pumpWidget(const SizedBox());
    expect(m.isChanged, isTrue);
  });

  testWidgets("emptying a secret's box keeps what was settled", (tester) async {
    final m = await show(tester, obj({'token': _secret}), held: ['token']);
    await tester.enterText(textIn('token'), 'saved');
    m.settle();
    await tester.pump();
    await tester.enterText(textIn('token'), 'saved and more');
    expect(m.isChanged, isTrue);
    await tester.enterText(textIn('token'), '');
    await tester.pump();
    expect(m.value(placeholder: '*'), {'token': 'saved'});
    expect(m.isChanged, isFalse);
  });
}
