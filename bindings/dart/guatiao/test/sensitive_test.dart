// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// A secret in Dart: built in the wiping allocator, never shown by
/// `toString`, read as a view over the tree's own memory, wiped on
/// demand, and answered by a slot its kind marks `@sensitive` as a
/// [Value] kept there rather than a `String`.
///
/// That the wiping allocator overwrites what it frees is the library's,
/// and is proven by its own tests; these check that Dart puts a secret
/// there and keeps it there.
@TestOn('vm')
library;

import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';
import 'package:guatiao/ffi.dart'
    show
        GUATIAO_ALLOC_WIPES,
        guatiao_kind_header,
        guatiao_list,
        guatiao_map,
        guatiao_provider_error,
        guatiao_str;
import 'package:guatiao/guatiao.dart';
import 'package:guatiao/kind_glue.dart';
import 'package:guatiao/src/kind_describer.dart';
import 'package:guatiao/src/kind_generator.dart';
import 'package:guatiao/src/kind_runtime.dart' show hold, release;
import 'package:guatiao/src/library.dart' as native;
import 'package:guatiao/src/value.dart' show moveOutOf;
import 'package:test/test.dart';

import 'fixtures/vault_kind.dart';
import 'support.dart';

const _secret = 'hunter2-SECRET';

bool _livesInWiping(Pointer<guatiao_value> node) {
  // Every owning arm is `{ptr, len, cap, alloc}`, after the tag and its
  // padding.
  final recorded = (node.cast<Uint8>() + 8 + 3 * sizeOf<IntPtr>())
      .cast<Pointer<guatiao_alloc>>()
      .value;
  return native.core().bindings.guatiao_alloc_is_wiping(recorded);
}

/// Blocks [_watching] freed while they still held the secret.
int _held = 0;
final _freed = <int>{};

Pointer<Void> _watchAlloc(Pointer<Void> ctx, int size, int align) =>
    malloc<Uint8>(size).cast();

void _watchFree(Pointer<Void> ctx, Pointer<Void> ptr, int size, int align) {
  if (ptr != nullptr) {
    _freed.add(ptr.address);
    final text = latin1.decode(ptr.cast<Uint8>().asTypedList(size));
    if (text.contains(_secret)) _held++;
  }
  malloc.free(ptr);
}

/// `malloc`, looking at every block as it is freed.
final Pointer<guatiao_alloc> _watching = () {
  final a = calloc<guatiao_alloc>();
  a.ref.struct_size = sizeOf<guatiao_alloc>();
  a.ref.alloc = Pointer.fromFunction(_watchAlloc);
  a.ref.free = Pointer.fromFunction(_watchFree);
  a.ref.flags = 0;
  return a;
}();

/// The same allocator claiming `GUATIAO_ALLOC_WIPES`, with a `ctx` of its
/// own: what another copy of the library, or a host's own wiping
/// allocator, looks like.
final Pointer<guatiao_alloc> _claiming = () {
  final a = calloc<guatiao_alloc>();
  a.ref.struct_size = sizeOf<guatiao_alloc>();
  a.ref.ctx = Pointer.fromAddress(0x1234);
  a.ref.alloc = Pointer.fromFunction(_watchAlloc);
  a.ref.free = Pointer.fromFunction(_watchFree);
  a.ref.flags = GUATIAO_ALLOC_WIPES;
  return a;
}();

final class Keeper implements DartVault {
  bool refuses = false;
  Object? pinError;

  /// A value of the caller's that [touch] tries to read and change while
  /// the caller has lent it, and what each attempt came to.
  Value? captured;
  String? revealed;
  String? changed;

  @override
  Object? read(String key) {
    if (refuses) throw NotFound(Status.notFound.code, _secret);
    return {'key': key, 'secret': _secret};
  }

  @override
  Object every() => {'one': _secret};

  @override
  Object pin() {
    final error = pinError;
    if (error != null) throw error;
    return _secret;
  }

  @override
  String label() {
    if (refuses) throw NotFound(Status.notFound.code, _secret);
    return 'keeper';
  }

  @override
  void touch(MapRef map) {
    final v = captured;
    if (v == null) return;
    try {
      v.asMap()['token']!.reveal((bytes) => bytes[0]);
      revealed = 'read';
    } on StateError {
      revealed = 'refused';
    }
    try {
      v.asMap()['user'] = 'bob';
      changed = 'changed';
    } on StateError {
      changed = 'refused';
    }
  }

  @override
  void keep(Value value) => value.close();

  @override
  bool inspect(MapRef map, ListRef list, Ref value, Value owned, Ref existing) {
    try {
      return map.isSensitive &&
          list.isSensitive &&
          value.isSensitive &&
          owned.isSensitive &&
          !existing.isSensitive;
    } finally {
      owned.close();
    }
  }

  @override
  Object history() => [_secret];
}

typedef _ReadC =
    Uint32 Function(
      Pointer<Void>,
      guatiao_str,
      Pointer<guatiao_value>,
      Pointer<guatiao_provider_error>,
    );
typedef _ReadDart =
    int Function(
      Pointer<Void>,
      guatiao_str,
      Pointer<guatiao_value>,
      Pointer<guatiao_provider_error>,
    );
typedef _ReadCollectionC =
    Uint32 Function(
      Pointer<Void>,
      Pointer<Void>,
      Pointer<guatiao_provider_error>,
    );

final class _PrivateFailure {
  bool formatted = false;

  @override
  String toString() {
    formatted = true;
    return _secret;
  }
}

/// The bytes a [ref] holds, read through its view and compared there.
bool _holds(Ref ref, String text) =>
    ref.reveal((bytes) => _same(bytes, utf8.encode(text)));

bool _same(List<int> a, List<int> b) {
  if (a.length != b.length) return false;
  for (var i = 0; i < a.length; i++) {
    if (a[i] != b[i]) return false;
  }
  return true;
}

void main() {
  test('the wiping allocator is the library\'s and the default is not', () {
    final core = native.core();
    expect(core.bindings.guatiao_alloc_is_wiping(core.wipingAlloc), isTrue);
    expect(core.bindings.guatiao_alloc_is_wiping(core.alloc), isFalse);
    expect(identical(core.wipingAlloc, core.wipingAlloc), isTrue);
  });

  test(
    'an allocator that claims the bit is recognised, and its trees are secrets',
    () {
      final core = native.core();
      expect(core.bindings.guatiao_alloc_is_wiping(_claiming), isTrue);
      expect(core.bindings.guatiao_alloc_is_wiping(_watching), isFalse);
      final secret = Value.fromDart({'password': _secret}, alloc: _claiming);
      addTearDown(secret.close);
      expect(secret.isSensitive, isTrue);
      final plain = Value.fromDart({'password': _secret}, alloc: _watching);
      addTearDown(plain.close);
      expect(plain.isSensitive, isFalse);
    },
  );

  test('a value built as a secret is never shown', () {
    final secret = Value.sensitive({'user': 'alice', 'password': _secret});
    addTearDown(secret.close);
    expect(secret.isSensitive, isTrue);
    expect(_livesInWiping(secret.pointer), isTrue);
    expect(secret.toString(), '[sensitive]');
    expect(secret.toString(), isNot(contains('hunter2')));
    final copy = Value.fromDart(secret);
    addTearDown(copy.close);
    final plain = Value({'user': 'alice'});
    addTearDown(plain.close);
    expect(plain.isSensitive, isFalse);
    expect(plain.toString(), contains('alice'));
  });

  test('a secret is read where it lives, through a view that cannot write', () {
    final secret = Value.sensitive(_secret);
    addTearDown(secret.close);
    final at = secret.pointer.ref.payload.text.ptr.address;
    secret.reveal((bytes) {
      expect(bytes.length, _secret.length);
      expect(_same(bytes, utf8.encode(_secret)), isTrue);
      expect(() => bytes[0] = 0, throwsUnsupportedError);
      // The tree's own bytes, not a copy: a byte changed where they live
      // reads back changed.
      final raw = Pointer<Uint8>.fromAddress(at);
      final was = raw.value;
      raw.value = 0x58;
      expect(bytes[0], 0x58);
      raw.value = was;
    });
    expect(() => Value({'a': 1}).reveal((_) {}), throwsStateError);
  });

  test('wipe overwrites a tree in an allocator that does not', () {
    _held = 0;
    Value.fromDart({'password': _secret, _secret: 1}, alloc: _watching).close();
    expect(_held, greaterThanOrEqualTo(2), reason: 'the control');
    _held = 0;
    final secret = Value.fromDart({
      'password': _secret,
      _secret: 1,
    }, alloc: _watching);
    secret.wipe();
    expect(_held, 0);
    expect(secret.isNull, isTrue);
    secret.close();
  });

  test('a secret copied into a plain tree stays in the wiping allocator', () {
    final secret = Value.sensitive(_secret);
    addTearDown(secret.close);
    final plain = Value({'user': 'alice'});
    addTearDown(plain.close);
    plain.asMap()['token'] = secret;
    final items = Value(['a']);
    addTearDown(items.close);
    items.asList()[0] = secret;
    final built = Value.fromDart(secret);
    addTearDown(built.close);
    for (final holder in [plain, items, built]) {
      expect(holder.isSensitive, isTrue, reason: '$holder');
      expect(holder.toString(), isNot(contains('hunter2')));
    }
  });

  test(
    'revealed bytes are read only during the call, which the value waits for',
    () {
      final v = Value.sensitive({'token': _secret, 'user': 'alice'});
      late List<int> kept;
      v.asMap()['token']!.reveal((bytes) {
        kept = bytes;
        expect(bytes.length, _secret.length);
        expect(() => v.close(), throwsStateError);
        expect(() => v.wipe(), throwsStateError);
        expect(() => v.asMap()['more'] = 'x', throwsStateError);
        expect(() => v.asMap().remove('user'), throwsStateError);
      });
      expect(() => kept[0], throwsStateError);
      expect(() => kept.length, throwsStateError);
      v.asMap()['more'] = 'x';
      v.close();
    },
  );

  test('a reveal through a borrowed view holds the value it reads', () {
    final v = Value({'pin': _secret});
    addTearDown(v.close);
    final borrowed = Ref.borrowedFrom(v, () => v.asMap()['pin']!.node());
    expect(
      () => borrowed.reveal((bytes) {
        v.asMap()['pin'] = 'y';
        return bytes[0];
      }),
      throwsStateError,
    );
    expect(
      () => borrowed.reveal((bytes) {
        v.close();
        return bytes[0];
      }),
      throwsStateError,
    );
    expect(v.isClosed, isFalse);
    expect(_holds(borrowed, _secret), isTrue);
  });

  group('a slot its kind marks sensitive', () {
    late DartVaultRemote vault;
    late int ctx;
    late Keeper keeper;
    setUp(() {
      keeper = Keeper();
      ctx = hold(keeper);
      vault = DartVault.kind.remote(
        DartVault.kind.tableFor(keeper),
        DartVault.kind.tableSize,
        Pointer<Void>.fromAddress(ctx),
      );
    });
    tearDown(() => release(ctx));

    test('answers a tree kept in the wiping allocator', () {
      final read = vault.read('k');
      addTearDown(read.close);
      expect(read.isSensitive, isTrue);
      expect(_livesInWiping(read.pointer), isTrue);
      expect(read.toString(), isNot(contains('hunter2')));
      expect(_holds(read.asMap()['secret']!, _secret), isTrue);
      final every = vault.every();
      addTearDown(every.close);
      expect(every.isSensitive, isTrue);
    });

    test('refuses to hand over or lend a value inside its reveal', () {
      final secret = Value.sensitive(_secret);
      addTearDown(secret.close);
      expect(
        () => secret.reveal((bytes) {
          vault.keep(secret);
          return bytes[0];
        }),
        throwsStateError,
      );
      expect(_holds(secret, _secret), isTrue);
      final plain = Value({'user': 'alice'});
      addTearDown(plain.close);
      plain.asMap()['token'] = secret;
      expect(
        () => plain.asMap()['token']!.reveal((bytes) {
          vault.touch(plain.asMap());
          return bytes[0];
        }),
        throwsStateError,
      );
      expect(_holds(plain.asMap()['token']!, _secret), isTrue);
      expect(plain.isSensitive, isTrue);
      vault.keep(secret);
      expect(secret.isAbsent, isTrue);
    });

    test('refuses a reveal or a change of a value while it is lent', () {
      final plain = Value({'user': 'alice'});
      addTearDown(plain.close);
      plain.asMap()['token'] = _secret;
      keeper.captured = plain;
      vault.touch(plain.asMap());
      expect(keeper.revealed, 'refused');
      expect(keeper.changed, 'refused');
      // Lent no longer: both go through.
      plain.asMap()['token']!.reveal((bytes) => bytes[0]);
      plain.asMap()['user'] = 'bob';
    });

    test('leaves a secret in a lent map in the wiping allocator', () {
      final plain = Value({'user': 'alice'});
      addTearDown(plain.close);
      final secret = Value.sensitive(_secret);
      addTearDown(secret.close);
      plain.asMap()['token'] = secret;
      vault.touch(plain.asMap());
      expect(plain.isSensitive, isTrue);
      expect(_livesInWiping(plain.asMap()['token']!.requireNode()), isTrue);
      expect(plain.toString(), isNot(contains('hunter2')));
    });

    test('answers text as a Value, never a String', () {
      final Value pin = vault.pin();
      addTearDown(pin.close);
      expect(pin.isSensitive, isTrue);
      expect(_holds(pin, _secret), isTrue);
      expect(vault.label(), 'keeper');
    });

    test('redacts a sensitive refusal and keeps an ordinary refusal', () {
      keeper.refuses = true;
      for (final (call, message) in [
        (() => vault.read('key'), '[sensitive]'),
        (vault.label, _secret),
      ]) {
        expect(
          call,
          throwsA(
            isA<NotFound>()
                .having((e) => e.code, 'code', Status.notFound.code)
                .having((e) => e.message, 'message', message)
                .having(
                  (e) => e.toString(),
                  'toString',
                  'GuatiaoException: notFound: $message',
                ),
          ),
        );
      }
    });

    test('the provider builds its refusal in the wiping allocator', () {
      keeper.refuses = true;
      final c = CallScope();
      addTearDown(c.close);
      final err = c.errorOut();
      final call = vault
          .slot(0)
          .cast<NativeFunction<_ReadC>>()
          .asFunction<_ReadDart>();
      try {
        expect(
          call(vault.ctx, c.str('key'), c.valueOut(), err),
          Status.notFound.code,
        );
        expect(err.ref.message.len, _secret.length);
        expect(
          native.core().bindings.guatiao_alloc_is_wiping(err.ref.message.alloc),
          isTrue,
        );
      } finally {
        final message = c.arena<guatiao_value>();
        message.ref.tag = Tag.string.code;
        message.ref.payload.text = err.ref.message;
        native.core().bindings.guatiao_value_wipe(message);
      }
    });

    test('builds converted arguments in the wiping allocator', () {
      final existing = Value(_secret);
      addTearDown(existing.close);
      expect(
        vault.inspect({'key': _secret}, [_secret], _secret, _secret, existing),
        isTrue,
      );
    });

    test('an infallible sensitive slot fails without formatting the error', () {
      final failure = _PrivateFailure();
      keeper.pinError = failure;
      expect(vault.pin, throwsA(isA<InternalError>()));
      expect(failure.formatted, isFalse);
    });

    for (final (name, data) in [
      ('every', {'key': _secret}),
      ('history', [_secret]),
    ]) {
      test('wipes the refused $name answer and a foreign message', () {
        final kind = DartVault.kind;
        final table = calloc<Uint8>(kind.tableSize);
        addTearDown(() => calloc.free(table));
        table
            .asTypedList(kind.tableSize)
            .setAll(
              0,
              kind.tableFor(keeper).cast<Uint8>().asTypedList(kind.tableSize),
            );
        final built = Value.fromDart(data, alloc: _watching);
        final node = moveOutOf(built);
        built.close();
        final words = Value.fromDart(_secret, alloc: _watching);
        final message = moveOutOf(words);
        words.close();
        final isMap = data is Map;
        final collectionBlock = isMap
            ? node.ref.payload.map.ptr.address
            : node.ref.payload.list.ptr.address;
        final messageBlock = message.ref.payload.text.ptr.address;
        final refuse = NativeCallable<_ReadCollectionC>.isolateLocal((
          Pointer<Void> ctx,
          Pointer<Void> out,
          Pointer<guatiao_provider_error> err,
        ) {
          if (isMap) {
            out.cast<guatiao_map>().ref = node.ref.payload.map;
          } else {
            out.cast<guatiao_list>().ref = node.ref.payload.list;
          }
          err.ref.status = Status.notFound.code;
          err.ref.message = message.ref.payload.text;
          return Status.notFound.code;
        }, exceptionalReturn: 100);
        addTearDown(refuse.close);
        final index = kind.slots.indexWhere((slot) => slot.name == name);
        final slots = (table + sizeOf<guatiao_kind_header>())
            .cast<Pointer<Void>>();
        slots[index] = refuse.nativeFunction.cast();
        final remote = kind.remote(table.cast(), kind.tableSize, vault.ctx);
        _held = 0;
        _freed.clear();
        try {
          expect(
            isMap ? remote.every : remote.history,
            throwsA(isA<NotFound>()),
          );
          expect(_freed, containsAll([collectionBlock, messageBlock]));
          expect(_held, 0);
        } finally {
          if (!_freed.contains(collectionBlock)) {
            native.core().bindings.guatiao_value_wipe(node);
          }
          if (!_freed.contains(messageBlock)) {
            native.core().bindings.guatiao_value_wipe(message);
          }
          calloc.free(node);
          calloc.free(message);
        }
      });
    }
  });

  test('the description marks the sensitive slots, and the hash does not', () {
    final declarations = File(
      repoPath([
        'bindings',
        'dart',
        'guatiao',
        'test',
        'fixtures',
        'vault_declarations.dart',
      ]),
    ).readAsStringSync();
    final described = describeDeclarations(declarations);
    final committed =
        jsonDecode(
              File(
                repoPath([
                  'bindings',
                  'dart',
                  'guatiao',
                  'test',
                  'fixtures',
                  'vault.kinds.json',
                ]),
              ).readAsStringSync(),
            )
            as Map<String, Object?>;
    expect(described, committed);
    final slots = ((committed['kinds']! as List).first as Map)['slots'] as List;
    expect(
      [for (final s in slots) (s as Map)['sensitive'] == true],
      [true, true, true, false, false, false, true, true],
    );
    final unmarked = declarations.replaceAll('  @sensitive\n', '');
    final plain = describeDeclarations(unmarked);
    int hashOf(Map<String, Object?> d) =>
        ((d['kinds']! as List).first as Map)['floor_hash'] as int;
    expect(hashOf(plain), hashOf(committed));
    expect(jsonEncode(plain), isNot(contains('sensitive')));
    // Committed formatted, as the package's format check wants it.
    final generated = generateKinds(
      committed,
      source: 'vault.kinds.json',
      command:
          'dart run guatiao:kind test/fixtures/vault.kinds.json -o '
          'test/fixtures/vault_kind.dart',
    );
    final scratch = Directory.systemTemp.createTempSync('vault_kind');
    addTearDown(() => scratch.deleteSync(recursive: true));
    final written = File('${scratch.path}/vault_kind.dart')
      ..writeAsStringSync(generated);
    final formatted = Process.runSync(Platform.resolvedExecutable, [
      'format',
      '--output=show',
      written.path,
    ]);
    expect(formatted.exitCode, 0, reason: '${formatted.stderr}');
    expect(
      (formatted.stdout as String).replaceAll('\r\n', '\n'),
      startsWith(
        File(
          repoPath([
            'bindings',
            'dart',
            'guatiao',
            'test',
            'fixtures',
            'vault_kind.dart',
          ]),
        ).readAsStringSync(),
      ),
    );
  });
}
