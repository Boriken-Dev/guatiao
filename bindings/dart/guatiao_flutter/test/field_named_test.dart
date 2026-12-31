// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The path a refusal's text names, lists and maps with their entries included.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

const _text = {'type': 'string'};
const _texts = {'type': 'array', 'items': _text};

void main() {
  setUpAll(setUpGuatiao);

  FormModel model(
    Map<String, Object?> properties, {
    Object? value,
    Iterable<String> held = const [],
    PartFor? partFor,
  }) {
    final made = FormModel(
      schema: obj(properties),
      value: value,
      held: held,
      partFor: partFor,
    );
    addTearDown(made.close);
    return made;
  }

  final frontends = {
    'type': 'array',
    'items': obj({'listen': _text, 'name': _text}),
  };

  test('an entry of a list and a field in it', () {
    final m = model(
      {'frontends': frontends, 'listen': _text},
      value: {
        'frontends': [
          {'listen': 'a'},
          <String, Object?>{},
        ],
      },
    );
    expect(
      m.fieldNamedIn('frontends[0].listen is not an address'),
      'frontends[0].listen',
    );
    // A field the entry holds nothing in is one of its fields still.
    expect(m.fieldNamedIn('frontends[1].name is bad'), 'frontends[1].name');
    expect(m.fieldNamedIn('frontends[0]: no listen'), 'frontends[0]');
    expect(m.fieldNamedIn('frontends[0].port is bad'), 'frontends[0]');
    expect(m.fieldNamedIn('at `frontends[1]`.'), 'frontends[1]');
    expect(m.fieldNamedIn('listen is bad'), 'listen');
  });

  test('an index that nothing holds names the list', () {
    final m = model(
      {'frontends': frontends, 'listen': _text},
      value: {
        'frontends': [
          {'listen': 'a'},
          {'listen': 'b'},
        ],
      },
    );
    expect(m.fieldNamedIn('frontends[7].listen is bad'), 'frontends');
    expect(m.fieldNamedIn('frontends[12] is bad'), 'frontends');
    expect(m.fieldNamedIn('frontends[7].tls[listen] is bad'), 'frontends');
  });

  test('frontends[1] is not read out of frontends[12]', () {
    final m = model(
      {'tags': _texts},
      value: {
        'tags': [for (var at = 0; at < 13; at++) 't$at'],
      },
    );
    expect(m.fieldNamedIn('tags[12] is bad'), 'tags[12]');
    expect(m.fieldNamedIn('tags[1] is bad'), 'tags[1]');
    expect(m.fieldNamedIn('tags[2]'), 'tags[2]');
    m.removeFromList('tags', 12);
    expect(m.fieldNamedIn('tags[12] is bad'), 'tags');
  });

  test('a key is matched as its path spells it', () {
    const keys = ['PATH', 'a.b', 'x]y', '0', 'say "hi"', 'see mode', 'mode'];
    final m = model(
      {
        'env': {'type': 'object', 'additionalProperties': _text},
        'mode': _text,
      },
      value: {
        'env': {for (final key in keys) key: 'v'},
      },
    );
    for (final key in keys) {
      final path = keyedPath('env', key);
      expect(m.fieldNamedIn('$path is refused'), path, reason: key);
    }
    expect(m.fieldNamedIn('env[HOME] is refused'), 'env');
    // What a key spells names no field.
    for (final key in ['my mode', 'mode', 'q]mode', 'a.mode']) {
      m.removeFromMap('env', 'mode');
      expect(
        m.fieldNamedIn('${keyedPath('env', key)} is refused'),
        'env',
        reason: key,
      );
    }
    // Outside a path's brackets it does.
    expect(m.fieldNamedIn('[mode] is refused'), 'mode');
    expect(m.fieldNamedIn('env[HOME] and mode are refused'), 'mode');
  });

  test('entries at any depth', () {
    final m = model(
      {
        'agents': {
          'type': 'array',
          'items': obj({
            'env': {
              'type': 'object',
              'additionalProperties': obj({'values': _texts}),
            },
          }),
        },
        'grid': {'type': 'array', 'items': _texts},
      },
      value: {
        'agents': [
          {
            'env': {
              'PATH': {
                'values': ['a', 'b'],
              },
            },
          },
        ],
        'grid': [
          ['a'],
        ],
      },
    );
    for (final path in [
      'agents[0].env[PATH].values[1]',
      'agents[0].env[PATH].values',
      'agents[0].env[PATH]',
      'agents[0].env',
      'grid[0][0]',
      'grid[0]',
    ]) {
      expect(m.fieldNamedIn('$path is bad'), path);
    }
    expect(
      m.fieldNamedIn('agents[0].env[PATH].values[2] is bad'),
      'agents[0].env[PATH].values',
    );
    expect(m.fieldNamedIn('agents[0].env[HOME].values'), 'agents[0].env');
  });

  test('a one-or-many field holding one value has it at its own path', () {
    final m = model(
      {
        'to': {
          'anyOf': [_text, _texts],
        },
      },
      value: {'to': 'a'},
    );
    expect(m.fieldNamedIn('to[0] is bad'), 'to');
    m.addToList('to', 'b');
    expect(m.fieldNamedIn('to[0] is bad'), 'to[0]');
    expect(m.fieldNamedIn('to[1] is bad'), 'to[1]');
  });

  test('entries a host holds', () {
    final m = model(
      {
        'env': {'type': 'object', 'additionalProperties': _text},
        'frontends': frontends,
      },
      held: ['env[TOKEN]', 'frontends[1].listen'],
    );
    expect(m.fieldNamedIn('env[TOKEN] is bad'), 'env[TOKEN]');
    expect(m.fieldNamedIn('frontends[1].listen is bad'), 'frontends[1].listen');
  });

  test('entries of a part and of a field beside', () {
    final m = model(
      {
        'kind': _text,
        'settings': {'type': 'object'},
      },
      value: {
        'kind': 'git',
        'settings': {
          'repos': ['a'],
        },
      },
      partFor: (field) => field.path == 'settings'
          ? FormPartReady('git', schema: obj({'repos': _texts}))
          : null,
    );
    expect(m.fieldNamedIn('settings.repos[0] is bad'), 'settings.repos[0]');
    // The part's fields are members, not keys of the object it is drawn in.
    expect(m.fieldNamedIn('settings[repos] is bad'), 'settings');
  });

  test('a closed model names its fields, with no entries', () {
    final made = FormModel(
      schema: obj({'tags': _texts}),
      value: {
        'tags': ['a'],
      },
    );
    made.close();
    expect(made.fieldNamedIn('tags[0] is bad'), 'tags');
  });
}
