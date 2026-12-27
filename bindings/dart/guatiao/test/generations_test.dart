// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// A kind that grew: its description read and written, every case of
/// reading a table, and the shelf kind served and called across both of
/// its generations, from Dart and from Rust, both ways round.
@TestOn('vm')
library;

import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';
import 'package:guatiao/ffi.dart'
    show checkStatus, guatiao_host_info, guatiao_str, guatiao_value, strOf;
import 'package:guatiao/guatiao.dart';
import 'package:guatiao/kind_glue.dart' show SlotCall;
import 'package:guatiao/kinds.dart';
import 'package:guatiao/src/kind_describer.dart'
    show checkKinds, describeDeclarations, generationHashesOf;
import 'package:guatiao/src/kind_generator.dart'
    show generateKinds, generateRemoteKinds;
import 'package:test/test.dart';

import 'fixtures/shelf_born_kind.dart' as born;
import 'fixtures/shelf_kind.dart' as grown;
import 'support.dart';

const _items = ['apple', 'pear', 'fig'];
final _twice = [
  for (final item in _items) ...[item, item],
];
int get _word => sizeOf<IntPtr>();

Map<String, Object?> _document(List<String> at) =>
    (jsonDecode(File(repoPath(at)).readAsStringSync()) as Map)
        .cast<String, Object?>();

Map<String, Object?> _grownDocument() =>
    _document(['examples', 'shelf_kind', 'include', 'shelf_kind.kinds.json']);

Map<String, Object?> _bornDocument() => _document([
  'examples',
  'shelf_kind',
  'born',
  'include',
  'shelf_kind.kinds.json',
]);

Matcher _says<T>(String words) =>
    throwsA(isA<T>().having((e) => e.toString(), 'message', contains(words)));

/// A shelf serving every slot.
final class Full extends Provider implements grown.Shelf, grown.ShelfCapacity {
  @override
  int count() => 3;

  @override
  int pack(grown.BasketRemote basket) {
    basket.destroy();
    return 0;
  }

  @override
  int capacity() => 12;
}

/// A shelf of the grown kind that does not offer `capacity`.
final class Uncapped extends Provider implements grown.Shelf {
  @override
  int count() => 3;

  @override
  int pack(grown.BasketRemote basket) {
    basket.destroy();
    return 0;
  }
}

/// What a test kind needs of [Kind] beyond its slots: nothing is called.
final class _Bare extends Kind<Never> {
  _Bare(List<KindSlot> slots, List<int> generations)
    : super(
        name: 'bare',
        floorHash: 1,
        isObject: false,
        slots: slots,
        generations: generations,
      );

  @override
  Never remote(
    Pointer<Void> table,
    int size,
    Pointer<Void> ctx, {
    SlotCall? scope,
    bool owned = false,
  }) => throw UnimplementedError();

  @override
  bool slotServedBy(Object target, int index) => false;

  @override
  bool slotServedByType<T>(int index) => false;

  @override
  Pointer<Void> shim(int index) => nullptr;

  @override
  String signature(int index) => 'u(p)';
}

void main() {
  setUpAll(setUpLibrary);

  group('a kind that grew, described', () {
    test('refuses generations of another length than the slots reach, and '
        'a since of 0', () {
      Map<String, Object?> changed(void Function(Map<String, Object?>) f) {
        final document = _grownDocument();
        f(((document['kinds']! as List).first as Map).cast());
        return document;
      }

      List<Map<String, Object?>> slots(Map<String, Object?> k) =>
          (k['slots']! as List).cast<Map<String, Object?>>();
      for (final write in [generateKinds, generateRemoteKinds]) {
        expect(
          () => write(changed((k) => k['generations'] = <int>[])),
          _says<FormatException>(
            'the slots reach generation 1, and the kind holds 0 generation hashes',
          ),
        );
        expect(
          () => write(changed((k) => k.remove('generations'))),
          _says<FormatException>('and the kind holds 0 generation hashes'),
        );
        expect(
          () => write(changed((k) => k['generations'] = [1, 2])),
          _says<FormatException>('and the kind holds 2 generation hashes'),
        );
        expect(
          () => write(changed((k) => slots(k)[2].remove('since'))),
          _says<FormatException>(
            'no slot says `since`: a kind that never grew has no `generations`',
          ),
        );
        expect(
          () => write(changed((k) => slots(k)[2]['since'] = 0)),
          _says<FormatException>(
            'since is 0: a slot the kind was born with says no `since`',
          ),
        );
      }
      expect(
        () => checkKinds(changed((k) => k['generations'] = [1, 2])),
        _says<FormatException>('and the kind holds 2 generation hashes'),
      );
      checkKinds(_grownDocument());
    });

    test('keeps the hashes of a Rust kind whose later slot takes a type of its '
        'own and an object, which its description cannot give again', () {
      final document = _document([
        'crates',
        'guatiao',
        'tests',
        'vectors',
        'typed_generations.kinds.json',
      ]);
      final desk = ((document['kinds']! as List).first as Map)
          .cast<String, Object?>();
      final hash = (desk['generations']! as List).single;
      expect(
        generationHashesOf(false, [
          for (final s in desk['slots']! as List)
            (s! as Map).cast<String, Object?>(),
        ]),
        isNot([hash]),
      );
      checkKinds(document);
      expect(generateKinds(document), contains('$hash'));
      expect(generateRemoteKinds(document), contains('read('));
    });

    test('a hand-written kind is refused as a document is', () {
      expect(
        () => _Bare(
          [
            const KindSlot('a', required: true),
            const KindSlot('b', required: true, since: 1),
          ],
          [7],
        ),
        _says<ArgumentError>(
          'a slot added after a kind was born may be absent',
        ),
      );
      expect(
        () => _Bare(
          [const KindSlot('a', required: true), const KindSlot('b', since: 2)],
          [7, 8],
        ),
        _says<ArgumentError>(
          'generations are numbered from 1 with none left out',
        ),
      );
      expect(
        () => _Bare(
          [
            const KindSlot('a', required: true),
            const KindSlot('b', since: 1),
            const KindSlot('c'),
          ],
          [7],
        ),
        _says<ArgumentError>(
          "a generation's slots come after every earlier generation's",
        ),
      );
      expect(
        () => _Bare([const KindSlot('a', required: true)], [7]),
        _says<ArgumentError>('a kind that never grew has no `generations`'),
      );
      final kind = _Bare(
        [
          const KindSlot('a', required: true),
          const KindSlot('b', since: 1),
          const KindSlot('c', since: 2),
        ],
        [7, 8],
      );
      expect(
        [kind.offsetOf(0), kind.offsetOf(1), kind.offsetOf(2)],
        [8, 8 + 2 * _word, 8 + 4 * _word],
      );
      expect(kind.floor, 8 + _word);
      expect(kind.tableSize, 8 + 5 * _word);
    });

    test('writes each later slot and the kind\'s generations, a kind that '
        'never grew as it was', () {
      final text = generateKinds(_grownDocument());
      expect(text, contains("KindSlot('capacity', since: 1)"));
      expect(text, contains('generations: const [2999282920],'));
      expect(text, contains('built before generation 1'));
      final older = generateKinds(_bornDocument());
      expect(older, isNot(contains('since')));
      expect(older, isNot(contains('generations')));
      expect(generateRemoteKinds(_grownDocument()), contains('capacity()'));
    });

    test('the committed fixtures are what the documents write', () {
      for (final (document, file) in [
        (_grownDocument(), 'shelf_kind.dart'),
        (_bornDocument(), 'shelf_born_kind.dart'),
      ]) {
        final committed = File(
          repoPath(['bindings', 'dart', 'guatiao', 'test', 'fixtures', file]),
        ).readAsStringSync();
        final head = committed.split('\n').take(2).toList();
        final scratch = Directory.systemTemp.createTempSync('shelf_kind');
        addTearDown(() => scratch.deleteSync(recursive: true));
        final written = File('${scratch.path}/$file')
          ..writeAsStringSync(
            generateKinds(
              document,
              source: head[0].split(' from ')[1].split('. DO NOT')[0],
              command: head[1].substring('// Regenerate: '.length),
            ),
          );
        final formatted = Process.runSync(Platform.resolvedExecutable, [
          'format',
          '--output=show',
          written.path,
        ]);
        expect(formatted.exitCode, 0, reason: '${formatted.stderr}');
        expect(
          (formatted.stdout as String).replaceAll('\r\n', '\n'),
          startsWith(committed),
        );
      }
    });

    test('a declaration marks a later slot @optional @Since(n), and is '
        'described as the Rust trait is', () {
      const declared = '''
import 'package:guatiao/describe.dart';

abstract interface class Shelf {
  U64 count();

  @fallible
  U64 pack(Taken<Basket> basket);

  @optional
  @Since(1)
  U64 capacity();
}

abstract interface class Basket implements ObjectKind {
  @fallible
  void put(String item);

  @optional
  @Since(1)
  @fallible
  void putMany(String item, U64 times);
}
''';
      final document = describeDeclarations(declared);
      final expected = _grownDocument();
      for (final kind in (expected['kinds']! as List).cast<Map>()) {
        kind.remove('doc');
        for (final slot in (kind['slots'] as List).cast<Map>()) {
          slot.remove('doc');
        }
      }
      expect(jsonEncode(document), jsonEncode(expected));
      expect(
        () => describeDeclarations(
          declared.replaceFirst(
            '@optional\n  @Since(1)\n  U64',
            '@Since(1)\n  U64',
          ),
        ),
        _says<FormatException>(
          'a slot added after a kind was born may be absent, so it is '
          'optional; mark it @optional',
        ),
      );
      expect(
        () => describeDeclarations(
          declared.replaceFirst('@Since(1)', '@Since(0)'),
        ),
        _says<FormatException>('@Since takes the generation the slot came in'),
      );
    });
  });

  group('reading a table of a kind that grew', () {
    late Registry reg;
    late Library library;
    late ProviderTable full;
    late ProviderTable uncapped;
    setUpAll(() {
      reg = Registry('dart-generations-tables', '0.1');
      library = Library(
        'dart_tables',
        '0.1.0',
        offers: [
          Offer.single(Full(), named: 'full', kinds: [grown.Shelf.kind]),
          Offer.single(
            Uncapped(),
            named: 'uncapped',
            kinds: [grown.Shelf.kind],
          ),
        ],
      );
      reg.registerLibrary(library);
      full = reg.providerTable('dart_tables_full', kind: 'shelf');
      uncapped = reg.providerTable('dart_tables_uncapped', kind: 'shelf');
    });
    tearDownAll(() {
      reg.close();
      library.close();
    });

    final kind = grown.Shelf.kind;
    final word = kind.floor;

    /// A copy of [from]'s table, [extra] zero bytes longer, its header
    /// saying so.
    Pointer<Uint8> copy(ProviderTable from, {int extra = 0}) {
      final size = kind.tableSize + extra;
      final table = calloc<Uint8>(size);
      addTearDown(() => calloc.free(table));
      for (var at = 0; at < kind.tableSize; at++) {
        table[at] = from.table.cast<Uint8>()[at];
      }
      table.cast<Uint32>().value = size;
      return table;
    }

    void setWord(Pointer<Uint8> table, int at, int value) =>
        (table + at).cast<UintPtr>().value = value;

    test('takes a table of every generation, its word holding the hash', () {
      expect(
        (full.table.cast<Uint8>() + word).cast<UintPtr>().value,
        2999282920,
      );
      final shelf = kind.bind(full);
      expect(shelf.generations, 2);
      expect(shelf.has('capacity'), isTrue);
      expect(shelf.capacity(), 12);
    });

    test('takes a table ending before a generation, its slots absent', () {
      final table = copy(full);
      table.cast<Uint32>().value = kind.floor;
      final shelf = kind.remote(table.cast(), kind.tableSize, full.ctx);
      expect(shelf.generations, 1);
      expect(shelf.has('capacity'), isFalse);
      expect(shelf.count, returnsNormally);
      expect(shelf.capacity, throwsA(isA<Unsupported>()));
    });

    test('takes a word of 0 beside null slots as a generation not offered', () {
      final table = copy(full);
      setWord(table, word, 0);
      setWord(table, word + _word, 0);
      final shelf = kind.remote(table.cast(), kind.tableSize, full.ctx);
      expect(shelf.generations, 1);
      expect(shelf.has('capacity'), isFalse);
    });

    test('refuses a word of 0 beside a filled slot, naming the generation', () {
      final table = copy(full);
      setWord(table, word, 0);
      expect(
        () => kind.remote(table.cast(), kind.tableSize, full.ctx),
        _says<FloorMismatch>(
          'generation 1 of `shelf` fills a slot and its hash word is 0',
        ),
      );
    });

    test('refuses a word holding another hash, naming the generation', () {
      final table = copy(full);
      setWord(table, word, 7);
      expect(
        () => kind.remote(table.cast(), kind.tableSize, full.ctx),
        _says<FloorMismatch>(
          'generation 1 of `shelf` was built from another declaration',
        ),
      );
    });

    test('refuses a size ending inside a generation, naming the sizes', () {
      final inside = kind.floor + _word;
      expect(
        () => kind.remote(copy(full).cast(), inside, full.ctx),
        _says<FloorMismatch>(
          'is $inside bytes, which is where no generation of the kind ends',
        ),
      );
    });

    test('takes a newer table, reading nothing past its own generations', () {
      final table = copy(full, extra: 2 * _word);
      setWord(table, kind.tableSize, 0xdead);
      setWord(table, kind.tableSize + _word, 1);
      final size = kind.tableSize + 2 * _word;
      final shelf = kind.remote(table.cast(), size, full.ctx);
      expect(shelf.generations, 2);
      expect(shelf.capacity(), 12);
      final older = born.Shelf.kind.remote(table.cast(), size, full.ctx);
      expect(older.generations, 1);
      expect(older.count(), 3);
    });

    test('leaves null a slot the object lacks, every word filled', () {
      expect(
        (uncapped.table.cast<Uint8>() + word).cast<UintPtr>().value,
        2999282920,
      );
      final shelf = kind.bind(uncapped);
      expect(shelf.generations, 2);
      expect(shelf.has('capacity'), isFalse);
      expect(shelf.capacity, throwsA(isA<Unsupported>()));
    });

    test('serves a kind that never grew as it was', () {
      final kind = born.Shelf.kind;
      expect(kind.generations, isEmpty);
      expect(kind.floor, kind.tableSize);
    });
  });

  group('a host at each generation over the shelf library at each', () {
    late Registry reg;
    setUpAll(() {
      reg = Registry('dart-generations', '0.1')
        ..scanDir(libraryDir(), rules: 'kind=shelf');
    });
    tearDownAll(() => reg.close());

    test('after the kind grew, over a library after it', () {
      final shelf = reg.bind('shelf_library_pantry', grown.Shelf.kind);
      expect(shelf.generations, 2);
      expect(shelf.has('capacity'), isTrue);
      expect(shelf.capacity(), 12);
      final basket = RecordingMany();
      expect(shelf.pack(basket), 6);
      expect(basket.told, [for (final item in _items) '$item*2']);
    });

    test('after the kind grew, over a library before it', () {
      final shelf = reg.bind('shelf_library_born_pantry', grown.Shelf.kind);
      expect(shelf.generations, 1);
      expect(shelf.has('capacity'), isFalse);
      expect(shelf.capacity, throwsA(isA<Unsupported>()));
      final basket = RecordingMany();
      expect(shelf.pack(basket), 6);
      expect(basket.told, _twice);
    });

    test('before the kind grew, over a library after it: the library runs '
        'its default for put_many', () {
      final shelf = reg.bind('shelf_library_pantry', born.Shelf.kind);
      expect(shelf.generations, 1);
      final basket = BornRecording();
      expect(shelf.pack(basket), 6);
      expect(basket.told, _twice);
    });

    test('before the kind grew, over a library before it', () {
      final shelf = reg.bind('shelf_library_born_pantry', born.Shelf.kind);
      expect(shelf.generations, 1);
      expect(shelf.count(), 3);
      final basket = BornRecording();
      expect(shelf.pack(basket), 6);
      expect(basket.told, _twice);
    });

    test('hands over a basket of the grown kind lacking put_many, which the '
        'library reads as offered with a null slot', () {
      final shelf = reg.bind('shelf_library_pantry', grown.Shelf.kind);
      final basket = Recording();
      expect(shelf.pack(basket), 6);
      expect(basket.told, _twice);
    });
  });

  group('Rust reads a shelf written in Dart', () {
    late Registry reg;
    late List<Library> libraries;
    late DynamicLibrary caller;
    setUpAll(() {
      caller = DynamicLibrary.open(
        '${libraryDir()}/${dllFilename('shelf_caller')}',
      );
      reg = Registry('dart-generations-caller', '0.1');
      libraries = [
        Library(
          'dart_shelf',
          '0.1.0',
          offers: [
            Offer.single(
              GrownPantry(),
              named: 'grown',
              kinds: [grown.Shelf.kind],
            ),
            Offer.single(
              UncappedPantry(),
              named: 'uncapped',
              kinds: [grown.Shelf.kind],
            ),
            Offer.single(BornPantry(), named: 'born', kinds: [born.Shelf.kind]),
          ],
        ),
      ];
      libraries.forEach(reg.registerLibrary);
    });
    tearDownAll(() {
      reg.close();
      for (final l in libraries) {
        l.close();
      }
    });

    Map<String, Object?> report(String function, String key) {
      final run = caller
          .lookupFunction<
            Uint32 Function(
              Pointer<guatiao_host_info>,
              guatiao_str,
              Pointer<guatiao_value>,
            ),
            int Function(
              Pointer<guatiao_host_info>,
              guatiao_str,
              Pointer<guatiao_value>,
            )
          >(function);
      final out = calloc<guatiao_value>();
      final status = using(
        (arena) => run(reg.host(), strOf(arena, key).ref, out),
      );
      final answer = Value.adopt(out);
      addTearDown(answer.close);
      checkStatus(status);
      return (answer.toDart()! as Map).cast<String, Object?>();
    }

    test('as a caller after the kind grew', () {
      seen.clear();
      expect(report('shelf_caller_run', 'dart_shelf_grown'), {
        'generations': 2,
        'count': 3,
        'packed': 6,
        'told': [for (final item in _items) '$item*2'],
        'capacity': 12,
      });
      final uncapped = report('shelf_caller_run', 'dart_shelf_uncapped');
      expect([uncapped['generations'], uncapped['capacity']], [2, null]);
      expect(report('shelf_caller_run', 'dart_shelf_born'), {
        'generations': 1,
        'count': 3,
        'packed': 6,
        'told': _twice,
        'capacity': null,
      });
      // The basket Rust hands over offers put_many; a shelf built before the
      // kind grew reads it as its own generation.
      expect(seen, [(2, true), (2, true), (1, false)]);
    });

    test('as a caller before the kind grew: the grown shelf asks for '
        'put_many and is told no', () {
      seen.clear();
      for (final key in ['dart_shelf_grown', 'dart_shelf_born']) {
        expect(report('shelf_caller_run_born', key), {
          'generations': 1,
          'count': 3,
          'packed': 6,
          'told': _twice,
          'capacity': null,
        }, reason: key);
      }
      expect(seen, [(1, false), (1, false)]);
    });
  });
}

/// A basket of the grown kind the host hands over, without `put_many`.
final class Recording implements grown.Basket {
  final List<String> told = [];

  @override
  void put(String item) => told.add(item);
}

/// A basket of the grown kind offering `put_many`.
final class RecordingMany extends Recording implements grown.BasketPutMany {
  @override
  void putMany(String item, int times) => told.add('$item*$times');
}

/// A basket of the kind as it was born.
final class BornRecording implements born.Basket {
  final List<String> told = [];

  @override
  void put(String item) => told.add(item);
}

/// What each Dart shelf's `pack` found of the basket it was handed: how
/// many generations it declares, and whether it offers `put_many`.
final List<(int, bool)> seen = [];

/// A shelf after the kind grew: packs through `put_many` where the basket
/// offers it.
base class UncappedPantry extends Provider implements grown.Shelf {
  @override
  int count() => _items.length;

  @override
  int pack(grown.BasketRemote basket) {
    try {
      final many = basket.has('put_many');
      seen.add((basket.generations, many));
      for (final item in _items) {
        if (many) {
          basket.putMany(item, 2);
        } else {
          basket
            ..put(item)
            ..put(item);
        }
      }
    } finally {
      basket.destroy();
    }
    return 2 * _items.length;
  }
}

/// The same, offering `capacity`.
final class GrownPantry extends UncappedPantry implements grown.ShelfCapacity {
  @override
  int capacity() => 12;
}

/// A shelf as the kind was born.
final class BornPantry extends Provider implements born.Shelf {
  @override
  int count() => _items.length;

  @override
  int pack(born.BasketRemote basket) {
    try {
      seen.add((basket.generations, false));
      for (final item in _items) {
        basket
          ..put(item)
          ..put(item);
      }
    } finally {
      basket.destroy();
    }
    return 2 * _items.length;
  }
}
