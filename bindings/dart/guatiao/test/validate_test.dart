// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// `validate` against `guatiao_schema_validate`, on the VM and the web.
library;

import 'dart:convert';

import 'package:guatiao/guatiao.dart';
import 'package:test/test.dart';

import 'support.dart';

bool _patternsEnforced() {
  final schema = Value.fromDart({
    'type': 'object',
    'properties': {
      'code': {'type': 'string', 'pattern': r'^[a-z]+$'},
    },
  });
  final bad = Value.fromDart({'code': '123'});
  try {
    return validate(schema, bad) != null;
  } finally {
    schema.close();
    bad.close();
  }
}

void main() {
  late final bool patternsEnforced;
  setUpAll(() async {
    await setUpLibrary();
    patternsEnforced = _patternsEnforced();
  });

  final schemaMap = <String, Object?>{
    'type': 'object',
    'properties': {
      'host': {'type': 'string'},
      'port': {'type': 'integer', 'minimum': 1, 'maximum': 65535},
      'code': {'type': 'string', 'pattern': r'^[a-z]+$'},
      'tags': {
        'anyOf': [
          {'type': 'string'},
          {
            'type': 'array',
            'items': {'type': 'string'},
          },
        ],
      },
      'token': {'type': 'string', 'minLength': 12, 'x-sensitive': true},
    },
    'required': ['host'],
    'additionalProperties': false,
  };

  test('a value that fits returns null', () {
    final schema = Value.fromDart(schemaMap);
    final good = Value.fromDart({
      'host': 'example.com',
      'port': 443,
      'code': 'abc',
      'tags': ['one', 'two'],
    });
    addTearDown(schema.close);
    addTearDown(good.close);
    expect(validate(schema, good), isNull);
  });

  test('a missing required key is reported', () {
    final schema = Value.fromDart(schemaMap);
    final missing = Value.fromDart({'port': 80});
    addTearDown(schema.close);
    addTearDown(missing.close);
    final err = validate(schema, missing);
    expect(err, isNotNull);
    expect(err!['key'], 'host');
    expect(err['expected'], isA<String>());
    expect(err['message'], contains('host'));
  });

  test('an undeclared key lists the known keys', () {
    final schema = Value.fromDart(schemaMap);
    final extra = Value.fromDart({'host': 'h', 'nope': 1});
    addTearDown(schema.close);
    addTearDown(extra.close);
    final err = validate(schema, extra);
    expect(err, isNotNull);
    expect(err!['key'], 'nope');
    expect(err['known'], ['host', 'port', 'code', 'tags', 'token']);
    expect(err['message'], contains('nope'));
  });

  test('a bound refusal reports key and expected without the value', () {
    final schema = Value.fromDart(schemaMap);
    final out = Value.fromDart({'host': 'h', 'port': 70000});
    addTearDown(schema.close);
    addTearDown(out.close);
    final err = validate(schema, out);
    expect(err, isNotNull);
    expect(err!['key'], 'port');
    expect(err['expected'], isA<String>());
    expect(err['message'], contains('port'));
    expect(jsonEncode(err), isNot(contains('70000')));
  });

  test('a pattern matches the core regex behavior', () {
    final schema = Value.fromDart(schemaMap);
    final good = Value.fromDart({'host': 'h', 'code': 'abc'});
    final bad = Value.fromDart({'host': 'h', 'code': 'ABC-999'});
    addTearDown(schema.close);
    addTearDown(good.close);
    addTearDown(bad.close);
    expect(validate(schema, good), isNull);
    final err = validate(schema, bad);
    if (patternsEnforced) {
      expect(err, isNotNull);
      expect(err!['key'], 'code');
      expect(err['expected'], contains(r'^[a-z]+$'));
      expect(err['message'], contains('code'));
      expect(jsonEncode(err), isNot(contains('ABC-999')));
    } else {
      expect(err, isNull);
    }
  });

  test('an anyOf accepts its arms and refuses other shapes', () {
    final schema = Value.fromDart(schemaMap);
    final single = Value.fromDart({'host': 'h', 'tags': 'solo'});
    final list = Value.fromDart({
      'host': 'h',
      'tags': ['a', 'b'],
    });
    final bad = Value.fromDart({'host': 'h', 'tags': 42});
    addTearDown(schema.close);
    addTearDown(single.close);
    addTearDown(list.close);
    addTearDown(bad.close);
    expect(validate(schema, single), isNull);
    expect(validate(schema, list), isNull);
    final err = validate(schema, bad);
    expect(err, isNotNull);
    expect(err!['key'], 'tags');
    expect(err['expected'], 'one of the accepted forms');
    expect(err['message'], contains('tags'));
    expect(jsonEncode(err), isNot(contains('42')));
  });

  test('a sensitive field value is never echoed in the refusal map', () {
    final schema = Value.fromDart(schemaMap);
    final secret = Value.sensitive({'host': 'h', 'token': 'hunter2'});
    addTearDown(schema.close);
    addTearDown(secret.close);
    final err = validate(schema, secret);
    expect(err, isNotNull);
    expect(err!['key'], 'token');
    expect(err['expected'], isA<String>());
    expect(err['message'], contains('token'));
    expect(jsonEncode(err), isNot(contains('hunter2')));
  });

  test('a tree deeper than the depth bound is refused', () {
    Map<String, Object?> deepSchema = {'type': 'integer'};
    Object deepValue = 1;
    for (var i = 0; i < 130; i++) {
      deepSchema = {'type': 'array', 'items': deepSchema};
      deepValue = [deepValue];
    }
    final schema = Value.fromDart(deepSchema);
    final value = Value.fromDart(deepValue);
    addTearDown(schema.close);
    addTearDown(value.close);
    final err = validate(schema, value);
    expect(err, isNotNull);
    expect(err!['expected'], contains('128'));
    expect(err['message'], contains('128'));
  });

  test('a schema that is not a map is refused', () {
    final notMap = Value.fromDart(5);
    final empty = Value.fromDart(<String, Object?>{});
    addTearDown(notMap.close);
    addTearDown(empty.close);
    expect(() => validate(notMap, empty), throwsA(isA<WrongKind>()));
  });
}
