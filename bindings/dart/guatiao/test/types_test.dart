// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// Value classes written from a schema: the committed file is what the
/// committed schema writes, a value reads into the classes and back, a
/// value that is not what the schema says is refused with its path, and a
/// schema the generator cannot type is refused naming where.
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:guatiao/guatiao.dart';
import 'package:guatiao/time.dart' as time;
import 'package:guatiao/types.dart';
import 'package:test/test.dart';

import 'fixtures/settings_types.dart';
import 'support.dart';

const _fixtures = ['bindings', 'dart', 'guatiao', 'test', 'fixtures'];

Settings _full() => Settings(
  host: '10.0.0.1',
  port: 8080,
  id: BigInt.parse('18446744073709551615'),
  ratio: 0.5,
  verbose: true,
  level: Level.serverTls,
  fallback: null,
  nickname: 'ana',
  quota: 3,
  tags: const ['a', 'b'],
  limits: const {'cpu': Limit(max: 4), 'mem': Limit(max: 64, softMax: 32)},
  auth: const AuthUserPass(username: 'ana', password: 'hunter2'),
  started: DateTime.utc(2026, 10, 21, 13, 45, 0, 500),
  day: time.PlainDate(2026, 10, 21),
  at: time.PlainTime(13, 45, 0, 500000000),
  when: time.PlainDateTime(
    time.PlainDate(2026, 10, 21),
    time.PlainTime(13, 45, 0),
  ),
  every: time.Span(days: 1, hours: 2),
  blob: Uint8List.fromList([0, 1, 255]),
  token: 'hunter2',
  root: const Node(
    name: 'a',
    children: [
      Node(name: 'b'),
      Node(
        name: 'c',
        parent: Node(name: 'a'),
      ),
    ],
  ),
  tls: const SettingsTls(cert: 'c.pem', pins: ['sha256:00']),
  class_: 'x',
);

Settings _read(Object? plain) {
  final value = Value.fromDart(plain);
  try {
    return Settings.fromValue(value);
  } finally {
    value.close();
  }
}

Map<String, Object?> _minimal() => {
  'host': 'h',
  'level': 'off',
  'auth': {'kind': 'ambient'},
  'limits': <String, Object?>{},
  'fallback': null,
  'quota': null,
};

/// The message of the refusal [read] throws.
String _refused(void Function() read) {
  try {
    read();
  } on BadValue catch (e) {
    return e.message;
  }
  fail('nothing was refused');
}

String _generated(Object? schema, {String? name}) =>
    generateTypes(schema, name: name);

String _refusedSchema(Object? schema, {String? name}) {
  try {
    _generated(schema, name: name);
  } on FormatException catch (e) {
    return e.message;
  }
  fail('the schema was typed');
}

Map<String, Object?> _root(Map<String, Object?> properties, {List? required}) =>
    {
      'title': 'Root',
      'type': 'object',
      'properties': properties,
      'required': ?required,
    };

void main() {
  setUpAll(setUpLibrary);

  test('the committed classes are what the committed schema writes', () async {
    final schema = await readRepoText([..._fixtures, 'settings.schema.json']);
    final committed = await readRepoText([..._fixtures, 'settings_types.dart']);
    expect(
      generateTypes(
        jsonDecode(schema),
        source: 'settings.schema.json',
        command:
            'dart run guatiao:kind types test/fixtures/settings.schema.json '
            '-o test/fixtures/settings_types.dart',
      ),
      committed,
    );
    expect(committed, isNot(contains('dart:ffi')));
  });

  test('a schema given as a value writes the same classes', () async {
    final text = await readRepoText([..._fixtures, 'settings.schema.json']);
    final plain = jsonDecode(text);
    final value = Value.fromDart(plain);
    addTearDown(value.close);
    expect(generateTypes(value), generateTypes(plain));
  });

  group('a value read into the classes and written back', () {
    test('every field kind round-trips through a value', () {
      final settings = _full();
      final value = settings.toValue();
      addTearDown(value.close);
      final back = Settings.fromValue(value);
      expect(back, settings);
      expect(back.hashCode, settings.hashCode);
      expect(back.id, BigInt.parse('18446744073709551615'));
      expect(back.started, DateTime.utc(2026, 10, 21, 13, 45, 0, 500));
      expect(back.auth, isA<AuthUserPass>());
      expect(back.root!.children![1].parent!.name, 'a');
    });

    test('a field left out is null and is written as left out', () {
      final settings = _read(_minimal());
      expect(settings.port, isNull);
      expect(settings.tags, isNull);
      expect(settings.fallback, isNull);
      expect(settings.auth, const AuthAmbient());
      expect(settings.toDart(), _minimal());
      expect(settings, _read(settings.toDart()));
    });

    test('a nullable field written as null reads as null', () {
      final settings = _read({..._minimal(), 'nickname': null});
      expect(settings.nickname, isNull);
      expect(settings.toDart().containsKey('nickname'), isFalse);
      expect(settings.toDart().containsKey('fallback'), isTrue);
    });

    test('a required nullable field is there, holding null', () {
      final settings = _read(_minimal());
      expect(settings.quota, isNull);
      final written = settings.toDart();
      expect(written.containsKey('quota'), isTrue);
      expect(written['quota'], isNull);
      expect(
        _refused(() => _read(_minimal()..remove('quota'))),
        r'$.quota: the field is missing',
      );
    });

    test('the wire keys are kept, the Dart names are camelCase', () {
      final settings = _read({
        ..._minimal(),
        'limits': {
          'cpu': {'max': 1, 'soft_max': 2},
        },
        'class': 'c',
      });
      expect(settings.limits['cpu']!.softMax, 2);
      expect(settings.class_, 'c');
      expect(settings.toDart()['class'], 'c');
      expect((settings.toDart()['limits'] as Map)['cpu'], {
        'max': 1,
        'soft_max': 2,
      });
    });

    test('a choice named as a Dart word or not an identifier', () {
      expect(Level.serverTls.wire, 'server-tls');
      expect(Level.default_.wire, 'default');
      expect(Level.name_.wire, 'name');
      for (final level in Level.values) {
        final value = level.toValue();
        addTearDown(value.close);
        expect(Level.fromValue(value), level);
      }
    });

    test('an arm of a variant is told by its tag', () {
      final settings = _read({
        ..._minimal(),
        'auth': {'kind': 'user-pass', 'username': 'u'},
      });
      expect(settings.auth, const AuthUserPass(username: 'u'));
      expect(settings.auth.toDart(), {'kind': 'user-pass', 'username': 'u'});
      final value = const AuthAmbient().toValue();
      addTearDown(value.close);
      expect(Auth.fromValue(value), const AuthAmbient());
      expect(const AuthAmbient() == const AuthUserPass(username: 'u'), isFalse);
    });

    test('fields named as what the generated code names', () {
      final Map<String, Object?> names = {
        'other': 'o',
        'value': {'max': 1},
        'plain': 2,
        'path': [
          {'max': 3},
        ],
        'map': {
          'k': {'max': 4},
        },
        'v': {'max': 5},
        'g': 'g',
        'hashCode': 6,
        'toString': true,
        'runtimeType': 7.5,
        'toDart': 'd',
        'toValue': 'w',
        'fromDart': 'f',
        'fromValue': 'u',
        'identical': 'i',
        'override': 'r',
        'int': 8,
        'bool': false,
        'double': 9.5,
      };
      SettingsNames read(Map<String, Object?> given) =>
          _read({..._minimal(), 'names': given}).names!;

      final one = read(names);
      expect(one.toDart(), names);
      expect(one, read(names));
      expect(one.hashCode, read(names).hashCode);
      expect(one == read({...names, 'other': 'p'}), isFalse);
      expect(one.other, 'o');
      expect(one.int_, 8);
      expect('$one', contains('other: o, '));
      final value = one.toValue();
      addTearDown(value.close);
      expect(SettingsNames.fromValue(value), one);
    });

    test('any value is read and written as it is', () {
      final Map<String, Object?> given = {
        ..._minimal(),
        'options': {
          'theme': 'dark',
          'size': 3,
          'nested': {
            'on': [true, null, 1.5],
          },
        },
        'steps': [
          1,
          'two',
          {'three': 3},
        ],
        'extra': ['whatever', 4],
      };
      final settings = _read(given);
      final Map<String, Object?>? options = settings.options;
      final List<Object?>? steps = settings.steps;
      expect(options!['size'], 3);
      expect(steps![1], 'two');
      expect(settings.toDart(), given);

      final value = settings.toValue();
      addTearDown(value.close);
      expect(Settings.fromValue(value), settings);
      expect(Settings.fromValue(value).hashCode, settings.hashCode);
      final other = _read({
        ...given,
        'options': {'theme': 'dark', 'size': 4},
      });
      expect(other == settings, isFalse);

      expect(
        _refused(() => _read({..._minimal(), 'options': 3})),
        r'$.options: expected a map, found a number',
      );
    });

    test('an IP address is its text, optional or not', () {
      final settings = _read({
        ..._minimal(),
        'address': '10.0.0.1',
        'peer': '::1',
      });
      final String? address = settings.address;
      final String? peer = settings.peer;
      expect(address, '10.0.0.1');
      expect(peer, '::1');
      expect(_read({..._minimal(), 'peer': null}).peer, isNull);
      expect(
        _refused(() => _read({..._minimal(), 'address': 1})),
        r'$.address: expected text, found a number',
      );
    });

    test('an untagged choice is read and written as it is', () {
      final Map<String, Object?> given = {
        ..._minimal(),
        'include': 'a*',
        'exclude': ['b*', 'c*'],
        'rules': [
          'd',
          ['e'],
        ],
        'match': {
          'name': 'm',
          'path': ['f'],
          'user': 'g',
        },
        'label': 'h',
        'tree': [
          'i',
          ['j'],
        ],
      };
      final settings = _read(given);
      final Object? include = settings.include;
      final List<Object?>? rules = settings.rules;
      final Map<String, Object?> open = settings.match!.openKeys;
      final String? label = settings.label;
      expect(include, 'a*');
      expect(settings.exclude, ['b*', 'c*']);
      expect(rules, hasLength(2));
      expect(open.keys, ['path', 'user']);
      expect(label, 'h');
      expect(settings.toDart(), given);

      final value = settings.toValue();
      addTearDown(value.close);
      final back = Settings.fromValue(value);
      expect(back, settings);
      expect(back.hashCode, settings.hashCode);
      expect(
        _read({
              ...given,
              'exclude': ['b*', 'x'],
            }) ==
            settings,
        isFalse,
      );
      expect(_read({..._minimal(), 'exclude': null}).exclude, isNull);
      expect('$settings', contains('include: [any value]'));
      expect('$settings', contains('label: h'));
    });

    test('a value no schema describes is not shown by toString', () {
      final settings = _read({
        ..._minimal(),
        'options': {'password': 'hunter2'},
        'extra': 'hunter2',
      });
      expect('$settings', isNot(contains('hunter2')));
      expect('$settings', contains('options: [any value]'));
    });

    test('any value where it is required, optional, or a definition', () {
      final written = generateTypes({
        'title': 'Root',
        'type': 'object',
        'properties': {
          'a': true,
          'b': {'description': 'Anything.', 'default': 3, 'x-order': 1},
          'c': {
            'anyOf': [
              <String, Object?>{},
              {'type': 'null'},
            ],
          },
          'd': {r'$ref': r'#/$defs/Json'},
          'e': {'type': 'object'},
          'f': {'type': 'array'},
        },
        'required': ['a', 'e'],
        r'$defs': {'Json': <String, Object?>{}},
      });
      for (final field in [
        'final Object? a;',
        'final Object? b;',
        'final Object? c;',
        'final Object? d;',
        'final Map<String, Object?> e;',
        'final List<Object?>? f;',
      ]) {
        expect(written, contains(field));
      }
      expect(written, isNot(contains('Object??')));
    });

    test('a class compares by contents, lists and maps included', () {
      expect(_full(), _full());
      expect(_full().hashCode, _full().hashCode);
      final other = _full().toDart()..['tags'] = ['a', 'c'];
      expect(_read(other) == _full(), isFalse);
    });

    test('a secret is not shown by toString', () {
      final shown = _full().toString();
      expect(shown, isNot(contains('hunter2')));
      expect(shown, contains('[sensitive]'));
      expect(shown, contains('host: 10.0.0.1'));
    });

    test('a secret in a list, a map or the open keys is not shown', () {
      final settings = _read({
        ..._minimal(),
        'tokens': ['hunter2', 'hunter3'],
        'credentials': {'db': 'hunter2', 'web': 'hunter3'},
        'master': 'hunter2',
        'vault': {'name': 'v', 'root': 'hunter2'},
      });
      final shown = '$settings';
      expect(shown, isNot(contains('hunter')));
      expect(shown, contains('tokens: [2 sensitive], '));
      expect(
        shown,
        contains('credentials: {db: [sensitive], web: [sensitive]}'),
      );
      expect(shown, contains('master: [sensitive], '));
      expect(
        '${settings.vault}',
        'SettingsVault(name: v, openKeys: {root: [sensitive]})',
      );
      expect('${_read(_minimal())}', contains('tokens: null, '));
    });

    test('a record with a secret, in a list, prints through its class', () {
      final settings = _read({
        ..._minimal(),
        'logins': [
          {'kind': 'user-pass', 'username': 'u', 'password': 'hunter2'},
        ],
      });
      expect(
        '$settings',
        contains('logins: [AuthUserPass(username: u, password: [sensitive])]'),
      );
    });
  });

  group('a value that is not what the schema says', () {
    test('a missing required field names its path', () {
      final plain = _minimal()..remove('host');
      expect(_refused(() => _read(plain)), r'$.host: the field is missing');
      final nested = {..._minimal(), 'tls': <String, Object?>{}};
      expect(
        _refused(() => _read(nested)),
        r'$.tls.cert: the field is missing',
      );
    });

    test('a field of the wrong kind says what it found, never the value', () {
      final message = _refused(
        () => _read({..._minimal(), 'host': 'ok', 'port': 'hunter2'}),
      );
      expect(message, r'$.port: expected an integer, found text');
      expect(message, isNot(contains('hunter2')));
      expect(
        _refused(() => _read({..._minimal(), 'ratio': 'x'})),
        r'$.ratio: expected a number, found text',
      );
      expect(
        _refused(() => _read({..._minimal(), 'verbose': 1})),
        r'$.verbose: expected a boolean, found a number',
      );
      expect(
        _refused(() => _read({..._minimal(), 'port': 1.5})),
        r'$.port: expected an integer, found a number',
      );
      expect(
        _refused(() => _read({..._minimal(), 'blob': 'x'})),
        r'$.blob: expected bytes, found text',
      );
    });

    test('a root that is not a map', () {
      final value = Value.fromDart([1]);
      addTearDown(value.close);
      expect(
        _refused(() => Settings.fromValue(value)),
        r'$: expected a map, found a list',
      );
    });

    test('null is refused where the schema does not allow it', () {
      expect(
        _refused(() => _read({..._minimal(), 'port': null})),
        r'$.port: expected an integer, found null',
      );
      expect(
        _refused(() => _read({..._minimal(), 'host': null})),
        r'$.host: expected text, found null',
      );
    });

    test('an unknown choice or tag names what would be accepted', () {
      expect(
        _refused(() => _read({..._minimal(), 'level': 'loud'})),
        r'$.level: expected one of off, warn, server-tls, default, name',
      );
      expect(
        _refused(
          () => _read({
            ..._minimal(),
            'auth': {'kind': 'other'},
          }),
        ),
        r'$.auth.kind: expected one of ambient, user-pass',
      );
      expect(
        _refused(
          () => _read({
            ..._minimal(),
            'auth': {'username': 'u'},
          }),
        ),
        r'$.auth.kind: the field is missing',
      );
    });

    test('an element of a list or a map is named by its position', () {
      expect(
        _refused(
          () => _read({
            ..._minimal(),
            'tags': ['a', 2],
          }),
        ),
        r'$.tags[1]: expected text, found a number',
      );
      expect(
        _refused(
          () => _read({
            ..._minimal(),
            'limits': {
              'cpu': {'max': 'x'},
            },
          }),
        ),
        r"$.limits['cpu'].max: expected an integer, found text",
      );
      expect(
        _refused(
          () => _read({
            ..._minimal(),
            'root': {
              'name': 'a',
              'children': [
                {
                  'name': 'b',
                  'children': [{}],
                },
              ],
            },
          }),
        ),
        r'$.root.children[0].children[0].name: the field is missing',
      );
    });

    test('text that is no date, time or length is refused', () {
      for (final field in ['day', 'at', 'when', 'every', 'started']) {
        final message = _refused(
          () => _read({..._minimal(), field: 'not a time'}),
        );
        expect(message, startsWith('\$.$field: expected '));
        expect(message, isNot(contains('not a time')));
      }
    });

    test('an integer past its width is a BigInt, never truncated', () {
      expect(
        _read({..._minimal(), 'id': BigInt.parse('9223372036854775808')}).id,
        BigInt.parse('9223372036854775808'),
      );
    });
  });

  group('the open keys of a record', () {
    final Map<String, Object?> plugin = {
      'name': 'p',
      'open_keys': true,
      'theme': 'dark',
      'nested': {
        'on': [null, 1.5],
      },
    };
    final Map<String, Object?> done = {
      'kind': 'done',
      'ticket': 't',
      'retries': 2,
    };
    final Map<String, Object?> limited = {
      'kind': 'limited',
      'cpu': {'max': 4},
      'mem.max': {'max': 64, 'soft_max': 32},
    };

    test('are read and written back, beside the fields and the tag', () {
      for (final job in [done, limited]) {
        final given = {..._minimal(), 'plugin': plugin, 'job': job};
        final settings = _read(given);
        expect(settings.toDart(), given);
        final value = settings.toValue();
        addTearDown(value.close);
        final back = Settings.fromValue(value);
        expect(back, settings);
        expect(back.hashCode, settings.hashCode);
      }
    });

    test('never hold a declared key or the tag', () {
      final read = SettingsPlugin.fromDart(plugin);
      expect(read.openKeys, isTrue);
      expect(read.openKeys_.keys, ['theme', 'nested']);
      expect((SettingsJob.fromDart(done) as SettingsJobDone).openKeys, {
        'retries': 2,
      });
      expect((SettingsJob.fromDart(limited) as SettingsJobLimited).openKeys, {
        'cpu': const Limit(max: 4),
        'mem.max': const Limit(max: 64, softMax: 32),
      });
    });

    test('are none unless given', () {
      expect(const SettingsPlugin(name: 'p').openKeys_, isEmpty);
      expect(const SettingsPlugin(name: 'p').toDart(), {'name': 'p'});
      expect(const SettingsJobDone(ticket: 't').openKeys, isEmpty);
      expect(const SettingsJobLimited().toDart(), {'kind': 'limited'});
    });

    test('count in comparing and hashing', () {
      final one = SettingsJob.fromDart(done);
      final other = SettingsJob.fromDart({...done, 'retries': 3});
      expect(one == other, isFalse);
      expect(one.hashCode == other.hashCode, isFalse);
      expect(one, const SettingsJobDone(ticket: 't', openKeys: {'retries': 2}));
      expect(
        SettingsPlugin.fromDart(plugin) ==
            SettingsPlugin.fromDart({...plugin, 'theme': 'light'}),
        isFalse,
      );
    });

    test('are printed, unless no schema describes them', () {
      expect(
        '${SettingsJob.fromDart(done)}',
        'SettingsJobDone(ticket: t, openKeys: {retries: 2})',
      );
      expect(
        '${SettingsPlugin.fromDart({'name': 'p', 'password': 'hunter2'})}',
        'SettingsPlugin(name: p, openKeys: null, openKeys_: [any value])',
      );
    });

    test('of another kind are refused with their path', () {
      final message = _refused(
        () => _read({
          ..._minimal(),
          'job': {...done, 'retries': 'hunter2'},
        }),
      );
      expect(message, r'$.job.retries: expected an integer, found text');
      expect(
        _refused(
          () => _read({
            ..._minimal(),
            'job': {
              'kind': 'limited',
              'cpu': {'max': 'x'},
            },
          }),
        ),
        r'$.job.cpu.max: expected an integer, found text',
      );
    });

    test('naming the tag or a declared key are not written', () {
      for (final key in ['kind', 'ticket']) {
        final job = SettingsJobDone(ticket: 't', openKeys: {key: 1});
        expect(_refused(job.toDart), contains("'$key'"));
        expect(_refused(job.toValue), contains("'$key'"));
      }
      // A declared field left out is a declared key all the same.
      const plugin = SettingsPlugin(name: 'p', openKeys_: {'open_keys': 'x'});
      expect(_refused(plugin.toDart), contains("'open_keys'"));
      expect(
        _refused(
          () => const SettingsJobLimited(
            openKeys: {'kind': Limit(max: 1)},
          ).toDart(),
        ),
        contains("'kind'"),
      );
    });

    test('are a member only where the schema leaves the record open', () {
      Map<String, Object?> record(Object? values) => {
        'title': 'Root',
        'type': 'object',
        'properties': {
          'a': {'type': 'string'},
        },
        'additionalProperties': ?values,
      };
      expect(_generated(record(null)), _generated(record(false)));
      expect(_generated(record(false)), isNot(contains('openKeys')));
      for (final any in [true, <String, Object?>{}]) {
        expect(
          _generated(record(any)),
          contains('final Map<String, Object?> openKeys;'),
        );
      }
      expect(
        _generated(
          record({
            'type': 'object',
            'properties': {
              'b': {'type': 'string'},
            },
          }),
        ),
        allOf(
          contains('final Map<String, RootOpenValue> openKeys;'),
          contains('final class RootOpenValue {'),
        ),
      );
      expect(
        _refusedSchema(record({'minimum': 3})),
        allOf(contains('#/additionalProperties'), contains('no `type`')),
      );
    });
  });

  group('a schema the generator cannot type', () {
    test('a bound with no type, an object of nothing', () {
      expect(
        _refusedSchema(
          _root({
            'x': {'minimum': 3},
          }),
        ),
        allOf(contains('#/properties/x'), contains('no `type`')),
      );
      expect(
        _refusedSchema(
          _root({
            'x': {
              'type': 'array',
              'items': {'not': <String, Object?>{}},
            },
          }),
        ),
        contains('#/properties/x/items'),
      );
    });

    test('a tuple, a choice with an arm that cannot be read, a oneOf', () {
      expect(
        _refusedSchema(
          _root({
            'x': {
              'type': 'array',
              'prefixItems': [
                {'type': 'integer'},
              ],
              'items': false,
            },
          }),
        ),
        contains('#/properties/x/prefixItems'),
      );
      for (final (arm, why) in [
        ({'minimum': 3}, 'no `type`'),
        ({r'$ref': r'#/$defs/Missing'}, 'names no definition'),
        ({'type': 'wombat'}, 'wombat'),
      ]) {
        expect(
          _refusedSchema(
            _root({
              'x': {
                'anyOf': [
                  {'type': 'string'},
                  arm,
                ],
              },
            }),
          ),
          allOf(contains('#/properties/x/anyOf/1'), contains(why)),
        );
      }
      expect(
        _refusedSchema(
          _root({
            'x': {
              'anyOf': [
                {'type': 'null'},
              ],
            },
          }),
        ),
        contains('#/properties/x/anyOf'),
      );
      expect(
        _refusedSchema(
          _root({
            'x': {
              'oneOf': [
                {'type': 'string'},
              ],
            },
          }),
        ),
        contains('#/properties/x/oneOf'),
      );
    });

    test('a remote reference, a missing definition, a choice of numbers', () {
      expect(
        _refusedSchema(
          _root({
            'x': {r'$ref': 'https://example.com/a.json'},
          }),
        ),
        contains('#/properties/x'),
      );
      expect(
        _refusedSchema(
          _root({
            'x': {r'$ref': r'#/$defs/Missing'},
          }),
        ),
        allOf(contains('#/properties/x'), contains('names no definition')),
      );
      expect(
        _refusedSchema(
          _root({
            'x': {
              'enum': [1, 2],
            },
          }),
        ),
        contains('#/properties/x/enum'),
      );
      expect(
        _refusedSchema(
          _root({
            'x': {'type': 'null'},
          }),
        ),
        contains('#/properties/x'),
      );
      expect(
        _refusedSchema(
          _root({
            'x': {'type': 'wombat'},
          }),
        ),
        contains('#/properties/x/type'),
      );
    });

    test('a root with no name, one that is not a class, a clashing name', () {
      expect(
        _refusedSchema({
          'type': 'object',
          'properties': {
            'x': {'type': 'string'},
          },
        }),
        contains('--name'),
      );
      expect(
        _refusedSchema({'title': 'T', 'type': 'string'}),
        contains('root'),
      );
      expect(
        _refusedSchema({
          'title': 'A',
          'type': 'object',
          'properties': {
            'x': {'type': 'string'},
          },
          r'$defs': {
            'A': {
              'type': 'object',
              'properties': {
                'y': {'type': 'string'},
              },
            },
          },
        }),
        contains('already made'),
      );
      expect(
        _refusedSchema({
          'title': 'String',
          'type': 'object',
          'properties': {
            'x': {'type': 'string'},
          },
        }),
        contains('`String`'),
      );
    });

    test('two fields that make one name, a choice that does', () {
      expect(
        _refusedSchema(
          _root({
            'a_b': {'type': 'string'},
            'aB': {'type': 'string'},
          }),
        ),
        contains('both make the field `aB`'),
      );
      expect(
        _refusedSchema(
          _root({
            'x': {
              'enum': ['a-b', 'a_b'],
            },
          }),
        ),
        contains('both make the name `aB`'),
      );
    });

    test('a variant arm that pins no tag, one tag twice', () {
      Object? variant(List<Object?> arms) => _root({
        'x': {'type': 'object', 'x-variant-tag': 't', 'oneOf': arms},
      });
      expect(
        _refusedSchema(
          variant([
            {
              'properties': {
                'u': {'type': 'string'},
              },
            },
          ]),
        ),
        contains('#/properties/x/oneOf/0/properties/t'),
      );
      Map<String, Object?> arm(String tag) => {
        'properties': {
          't': {'const': tag},
        },
        'required': ['t'],
      };
      expect(
        _refusedSchema(variant([arm('a'), arm('a')])),
        contains('two arms are tagged `a`'),
      );
    });

    test('a reference cycle through no class', () {
      expect(
        _refusedSchema({
          'title': 'R',
          'type': 'object',
          'properties': {
            'x': {r'$ref': r'#/$defs/A'},
          },
          r'$defs': {
            'A': {r'$ref': r'#/$defs/A'},
          },
        }),
        contains('cycle'),
      );
    });
  });

  group('what the generator accepts', () {
    test('the root named by --name, a nullable root field, a def alias', () {
      final text = generateTypes({
        'type': 'object',
        'properties': {
          'when': {r'$ref': r'#/$defs/Stamp'},
          'size': {
            'anyOf': [
              {'type': 'integer', 'minimum': -1, 'maximum': 1},
              {'type': 'null'},
            ],
          },
        },
        r'$defs': {
          'Stamp': {'type': 'string', 'format': 'date-time'},
        },
      }, name: 'event log');
      expect(text, contains('final class EventLog {'));
      expect(text, contains('final DateTime? when;'));
      expect(text, contains('final int? size;'));
      expect(text, isNot(contains('class Stamp')));
      expect(text, contains('// dart format off'));
    });

    test('an anyOf that only narrows the type beside it', () {
      final ip = [
        {'format': 'ipv4'},
        {'format': 'ipv6', 'title': 'v6'},
      ];
      final address = {'type': 'string', 'anyOf': ip};
      final optional = {
        'anyOf': [
          address,
          {'type': 'null'},
        ],
      };
      final text = generateTypes({
        ..._root(
          {
            'a': address,
            'b': optional,
            'c': {
              'type': ['string', 'null'],
              'anyOf': ip,
            },
            'd': {
              'type': 'integer',
              'anyOf': [
                {'maximum': 0},
                {'minimum': 10, 'multipleOf': 5},
              ],
            },
            'e': {
              'type': 'array',
              'items': {r'$ref': r'#/$defs/Ip'},
            },
            'f': {
              'type': 'object',
              'x-variant-tag': 't',
              'oneOf': [
                {
                  'properties': {
                    't': {'const': 'on'},
                    'from': optional,
                  },
                  'required': ['t'],
                },
              ],
            },
          },
          required: ['a', 'c'],
        ),
        r'$defs': {'Ip': address},
      });
      for (final field in [
        'final String a;',
        'final String? b;',
        'final String? c;',
        'final int? d;',
        'final List<String>? e;',
        'final String? from;',
      ]) {
        expect(text, contains(field));
      }
    });

    test('an untagged choice: one Dart type, or any value and no class', () {
      Object? choice(List<Object?> arms) => {'anyOf': arms};
      final text = generateTypes({
        ..._root({
          'a': choice([
            {'type': 'string'},
            {'type': 'string', 'maxLength': 3},
          ]),
          'b': choice([
            {r'$ref': r'#/$defs/Pair'},
            {r'$ref': r'#/$defs/Pair'},
            {'type': 'null'},
          ]),
          'c': choice([
            {'type': 'string'},
            {
              'type': ['string', 'null'],
            },
          ]),
          'd': choice([
            {'type': 'string'},
            {
              'type': 'object',
              'properties': {
                'day': {'type': 'string', 'format': 'date'},
                'raw': {'type': 'bytes'},
                'mode': {
                  'enum': ['on'],
                },
              },
            },
            {'type': 'null'},
          ]),
          'e': choice([<String, Object?>{}, <String, Object?>{}]),
          'f': choice([
            {'type': 'string', 'format': 'date'},
            {'type': 'string'},
          ]),
        }),
        r'$defs': {
          'Pair': {
            'type': 'object',
            'properties': {
              'x': {'type': 'boolean'},
            },
          },
        },
      });
      for (final field in [
        'final String? a;',
        'final Pair? b;',
        'final String? c;',
        'final Object? d;',
        'final Object? e;',
        'final Object? f;',
      ]) {
        expect(text, contains(field));
      }
      expect(
        RegExp(r'^(final class|enum) ', multiLine: true).allMatches(text),
        hasLength(2),
      );
      expect(text, isNot(contains('time.dart')));
      expect(text, isNot(contains('typed_data')));
    });

    test('a definition that is a choice holding itself', () {
      // Whichever of the two is defined first.
      final tree = {
        'anyOf': [
          {'type': 'string'},
          {r'$ref': r'#/$defs/Many'},
        ],
      };
      final many = {
        'type': 'array',
        'items': {r'$ref': r'#/$defs/Tree'},
      };
      for (final defs in [
        {'Tree': tree, 'Many': many},
        {'Many': many, 'Tree': tree},
      ]) {
        for (final first in ['Tree', 'Many']) {
          final text = generateTypes({
            ..._root({
              first: {r'$ref': '#/\$defs/$first'},
            }),
            r'$defs': defs,
          });
          expect(
            text,
            contains(
              first == 'Tree'
                  ? 'final Object? tree;'
                  : 'final List<Object?>? many;',
            ),
          );
        }
      }
      expect(
        _refusedSchema({
          ..._root({
            'x': {r'$ref': r'#/$defs/Loop'},
          }),
          r'$defs': {
            'Loop': {
              'type': 'array',
              'items': {r'$ref': r'#/$defs/Loop'},
            },
          },
        }),
        contains('cycle'),
      );
    });

    test('wherever a secret is marked, toString does not print it', () {
      final secret = {'type': 'string', 'x-sensitive': true};
      final list = {'type': 'array', 'items': secret};
      final text = generateTypes({
        ..._root({
          'a': {'type': 'array', 'items': list},
          'b': {'type': 'object', 'additionalProperties': list},
          'c': {r'$ref': r'#/$defs/Key'},
          'd': {
            'type': 'array',
            'items': {r'$ref': r'#/$defs/Key'},
          },
          'e': {
            'anyOf': [
              {
                'enum': ['on'],
                'writeOnly': true,
              },
              {'type': 'null'},
            ],
          },
          'f': {
            'anyOf': [
              {'type': 'string'},
              secret,
            ],
          },
          'h': {
            'type': 'array',
            'items': {'x-sensitive': true},
          },
          'i': {r'$ref': r'#/$defs/Keys'},
          'j': {
            'anyOf': [
              list,
              {'type': 'null'},
            ],
          },
        }),
        r'$defs': {
          'Key': {
            'type': 'object',
            'x-sensitive': true,
            'properties': {
              'pem': {'type': 'string'},
            },
          },
          'Keys': list,
        },
      });
      for (final shown in [
        r'a: ${g.hiddenList(a)}',
        r'b: ${g.hiddenMap(b)}',
        'c: [sensitive]',
        r'd: ${g.hiddenList(d)}',
        'e: [sensitive]',
        'f: [sensitive]',
        r'h: ${g.hiddenList(h)}',
        r'i: ${g.hiddenList(i)}',
        r'j: ${g.hiddenList(j)}',
        r'pem: $pem',
      ]) {
        expect(text, contains(shown));
      }
    });

    test('a root that is a reference to a definition', () {
      final text = generateTypes({
        r'$ref': r'#/$defs/Pair',
        r'$defs': {
          'Pair': {
            'type': 'object',
            'properties': {
              'a': {'type': 'boolean'},
            },
            'required': ['a'],
          },
        },
      });
      expect(text, contains('final class Pair {'));
    });

    test('an enumeration and a variant at the root', () {
      expect(
        generateTypes({
          'title': 'Mode',
          'type': 'string',
          'enum': ['a', 'b'],
        }),
        contains('enum Mode {'),
      );
      expect(
        generateTypes({
          'title': 'Shape',
          'type': 'object',
          'x-variant-tag': 'type',
          'oneOf': [
            {
              'properties': {
                'type': {'const': 'square'},
                'side': {'type': 'number'},
              },
              'required': ['type', 'side'],
            },
          ],
        }),
        allOf(
          contains('sealed class Shape {'),
          contains('final class ShapeSquare extends Shape {'),
        ),
      );
    });

    test('a map of lists, a list of maps, a list of optionals', () {
      final text = generateTypes(
        _root({
          'a': {
            'type': 'object',
            'additionalProperties': {
              'type': 'array',
              'items': {'type': 'integer'},
            },
          },
          'b': {
            'type': 'array',
            'items': {
              'type': 'object',
              'additionalProperties': {'type': 'string'},
            },
          },
          'c': {
            'type': 'array',
            'items': {
              'type': ['string', 'null'],
            },
          },
        }),
      );
      expect(text, contains('final Map<String, List<int>>? a;'));
      expect(text, contains('final List<Map<String, String>>? b;'));
      expect(text, contains('final List<String?>? c;'));
    });
  });
}
