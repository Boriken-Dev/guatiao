// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The value without its secrets: only what is known to be open is in it.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

const _text = {'type': 'string'};
const _secret = {'type': 'string', 'x-sensitive': true};

/// Every secret in these values says `hush`.
FormModel _model(
  Map<String, Object?> schema,
  Map<String, Object?> value, {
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

Map<String, Object?> _variant() => {
  'x-variant-tag': 'kind',
  'oneOf': [
    obj({
      'kind': {'const': 'token'},
      'token': _secret,
      'user': _text,
    }),
  ],
};

void main() {
  setUpAll(setUpGuatiao);

  test('fields, groups and what the schema does not describe', () {
    final m = _model(
      {
        ...obj({
          'name': _text,
          'count': {'type': 'integer'},
          'on': {'type': 'boolean'},
          'pick': {
            'enum': ['x', 'y'],
          },
          'maybe': {
            'type': ['string', 'null'],
          },
          'key': _secret,
          'once': {..._text, 'writeOnly': true},
          'masked': _text,
          'cond': {
            'type': 'string',
            'allOf': [
              {'x-sensitive': true},
            ],
          },
          'loose': <String, Object?>{},
          'bag': <String, Object?>{},
          'wrong': _text,
          'group': obj({'a': _text, 'key': _secret}),
          'vault': {
            ...obj({'a': _text}),
            'x-sensitive': true,
          },
          'away': _text,
        }),
        'required': ['maybe'],
      },
      {
        'name': 'a',
        'count': 3,
        'on': false,
        'pick': 'y',
        'key': 'hush',
        'once': 'hush',
        'masked': 'hush',
        'cond': 'hush',
        'loose': 'hush',
        'bag': {'x': 'hush'},
        'wrong': {'x': 'hush'},
        'extra': 'hush',
        'group': {'a': 'b', 'key': 'hush', 'more': 'hush'},
        'vault': {'a': 'hush'},
        'away': 'kept',
      },
      form: {
        'fields': {
          'masked': {'widget': 'password'},
          'away': {
            'visibleWhen': {'field': 'name', 'equals': 'never'},
          },
        },
      },
    );
    expect(m.openValue(), {
      'name': 'a',
      'count': 3,
      'on': false,
      'pick': 'y',
      'group': {'a': 'b'},
      'away': 'kept',
      'maybe': null,
    });
    // What was typed since is a secret all the same.
    m.setText('key', 'hush hush');
    m.setText('masked', 'hush hush');
    expect('${m.openValue()}', isNot(contains('hush')));
  });

  test('lists and maps keep their places', () {
    final m = _model(
      obj({
        'tags': {'type': 'array', 'items': _text},
        'pins': {'type': 'array', 'items': _secret},
        'codes': {'type': 'array', 'items': _text},
        'env': {'type': 'object', 'additionalProperties': _text},
        'rows': {
          'type': 'array',
          'items': obj({'host': _text, 'key': _secret}),
        },
        'by': {
          'type': 'object',
          'additionalProperties': obj({'host': _text, 'key': _secret}),
        },
        'grid': {
          'type': 'array',
          'items': {'type': 'array', 'items': _text},
        },
        'word': {
          'anyOf': [
            _text,
            {'type': 'array', 'items': _text},
          ],
        },
      }),
      {
        'tags': ['a', 'b', ''],
        'pins': ['hush'],
        'codes': ['one', 'hush', 'three'],
        'env': {'A': '1', 'B': 'hush'},
        'rows': [
          {'host': 'h', 'key': 'hush'},
          {'key': 'hush'},
          {'host': 'i'},
        ],
        'by': {
          'x': {'host': 'h', 'key': 'hush'},
          'y': {'key': 'hush'},
          'z': {'host': 'hush'},
        },
        'grid': [
          ['a'],
          [
            {'deep': 'hush'},
          ],
        ],
        'word': ['b', 'c'],
      },
      held: ['codes[1]', 'env[B]', 'by[z]'],
    );
    // A secret typed where the host held one stays one.
    m.addToList('codes', 'hush');
    expect(m.openValue(), {
      'tags': ['a', 'b', ''],
      'codes': ['one', null, 'three', 'hush'],
      'env': {'A': '1'},
      'rows': [
        {'host': 'h'},
        <String, Object?>{},
        {'host': 'i'},
      ],
      'by': {
        'x': {'host': 'h'},
        'y': <String, Object?>{},
      },
      'grid': [
        ['a'],
        [null],
      ],
      'word': ['b', 'c'],
    });
  });

  test('variants, by the arm each names', () {
    final m = _model(
      obj({
        'auth': _variant(),
        'lost': _variant(),
        'list': {'type': 'array', 'items': _variant()},
        'map': {'type': 'object', 'additionalProperties': _variant()},
        'typed': {'type': 'array', 'items': _variant()},
      }),
      {
        'auth': {'kind': 'token', 'token': 'hush', 'user': 'u', 'more': 'hush'},
        'lost': {'kind': 'other', 'user': 'hush'},
        'list': [
          {'kind': 'token', 'token': 'hush', 'user': 'v'},
          {'kind': 'other', 'user': 'hush'},
        ],
        'map': {
          'k': {'kind': 'token', 'token': 'hush', 'user': 'w'},
        },
        'typed': [
          {'kind': 'token', 'user': 'a', 'undeclared': 'hush'},
        ],
      },
    );
    final open = m.openValue();
    expect('$open', isNot(contains('hush')));
    expect(open['auth'], {'kind': 'token', 'user': 'u'});
    expect(open, isNot(contains('lost')));
    // A list or a map with a secret arm field is read entry by entry.
    for (final (path, expected) in [
      (
        'list',
        [
          {'kind': 'token', 'user': 'v'},
          null,
        ],
      ),
      (
        'map',
        {
          'k': {'kind': 'token', 'user': 'w'},
        },
      ),
    ]) {
      expect(open[path], expected, reason: path);
    }
  });

  test('parts: what is not known is left out', () {
    final m = _model(
      obj({
        'ready': obj({}),
        'later': obj({}),
        'who': _text,
        'folded': obj({'a': _text}),
      }),
      {
        'ready': {'a': 'b', 'key': 'hush', 'more': 'hush'},
        'later': {'a': 'hush'},
        'who': 'w',
        'folded': {'a': 'hush'},
      },
      form: {
        'fields': {
          'folded': {
            'visibleWhen': {'field': 'who', 'equals': 'never'},
          },
        },
      },
      partFor: (slot) => switch (slot.path) {
        'ready' => FormPartReady(
          'r',
          schema: obj({'a': _text, 'key': _secret}),
        ),
        'later' => const FormPartPending('l'),
        _ => null,
      },
    );
    expect(m.openValue(), {
      'ready': {'a': 'b'},
      'who': 'w',
      'folded': <String, Object?>{},
    });
  });
}
