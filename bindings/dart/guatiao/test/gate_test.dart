// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// What a host's own thread sees calling what this isolate serves: a value
/// slot, a slot with no answer, an object's destroy, a provider's
/// `available`, `create` and `destroy`. With a gate in the library, a call
/// from another thread is answered while the isolate is idle and refused at
/// once while it is inside the call that waits for that thread; without
/// one only the isolate's own thread may call, as it always could.
///
/// The host is `fixtures/gate_threads.c`, built here. Run as well compiled
/// ahead of time: `dart compile exe test/gate_test.dart`.
@TestOn('vm')
library;

import 'dart:ffi';
import 'dart:io';
import 'dart:isolate';

import 'package:guatiao/ffi.dart';
import 'package:guatiao/kinds.dart';
import 'package:guatiao/src/gate.dart' show gateEnter, gateLeave, hasGate;
import 'package:guatiao/src/kind_runtime.dart' show hold, liveObjects;
import 'package:test/test.dart';

// ignore: avoid_relative_lib_imports
import '../../../../examples/greeter_kind/dart/lib/greeter_kind.dart';
import 'support.dart';

const int _busy = 14;

const int _count = 0;
const int _heard = 1;
const int _destroy = 2;
const int _available = 3;
const int _create = 4;
const int _destroyInstance = 5;

/// A counter provider: `count` answers how often it was asked.
final class Tally extends Provider implements Counter {
  Tally([Map<String, Object?> config = const {}])
    : n = (config['from'] as int?) ?? 0;

  int n;

  @override
  int count() => ++n;
}

/// A listener object: what it heard, and whether its holder destroyed it.
final class Ear implements Listener, Disposable {
  final List<String> said = <String>[];
  bool disposed = false;

  @override
  void heard(String what) => said.add(what);

  @override
  void dispose() => disposed = true;
}

/// The fixture: one call per handle, made on a thread of its own or on
/// this one.
final class _Host {
  _Host(DynamicLibrary lib)
    : _new = lib
          .lookupFunction<
            Pointer<Void> Function(
              Int32,
              Pointer<Void>,
              Pointer<Void>,
              Pointer<Void>,
            ),
            Pointer<Void> Function(
              int,
              Pointer<Void>,
              Pointer<Void>,
              Pointer<Void>,
            )
          >('gt_new'),
      free = lib
          .lookupFunction<
            Void Function(Pointer<Void>),
            void Function(Pointer<Void>)
          >('gt_free'),
      done = lib
          .lookupFunction<
            Int32 Function(Pointer<Void>),
            int Function(Pointer<Void>)
          >('gt_done'),
      status = lib
          .lookupFunction<
            Uint32 Function(Pointer<Void>),
            int Function(Pointer<Void>)
          >('gt_status'),
      out = lib
          .lookupFunction<
            Int64 Function(Pointer<Void>),
            int Function(Pointer<Void>)
          >('gt_out'),
      made = lib
          .lookupFunction<
            Pointer<Void> Function(Pointer<Void>),
            Pointer<Void> Function(Pointer<Void>)
          >('gt_made'),
      elapsedMs = lib
          .lookupFunction<
            Int64 Function(Pointer<Void>),
            int Function(Pointer<Void>)
          >('gt_elapsed_ms'),
      start = lib
          .lookupFunction<
            Void Function(Pointer<Void>),
            void Function(Pointer<Void>)
          >('gt_start'),
      run = lib
          .lookupFunction<
            Int32 Function(Pointer<Void>, Int32),
            int Function(Pointer<Void>, int)
          >('gt_run'),
      here = lib
          .lookupFunction<
            Void Function(Pointer<Void>),
            void Function(Pointer<Void>)
          >('gt_here');

  final Pointer<Void> Function(int, Pointer<Void>, Pointer<Void>, Pointer<Void>)
  _new;
  final void Function(Pointer<Void>) free;
  final int Function(Pointer<Void>) done;
  final int Function(Pointer<Void>) status;
  final int Function(Pointer<Void>) out;
  final Pointer<Void> Function(Pointer<Void>) made;
  final int Function(Pointer<Void>) elapsedMs;
  final void Function(Pointer<Void>) start;
  final int Function(Pointer<Void>, int) run;
  final void Function(Pointer<Void>) here;

  /// A call of [shape] through [fn], freed when the test ends.
  Pointer<Void> call(
    int shape,
    Pointer<Void> fn,
    Pointer<Void> ctx, [
    Pointer<Void>? arg,
  ]) {
    final c = _new(shape, fn, ctx, arg ?? nullptr);
    addTearDown(() => free(c));
    return c;
  }

  /// [c] made on a thread of its own while this isolate waits in its event
  /// loop.
  Future<void> fromThread(Pointer<Void> c) async {
    start(c);
    final waited = Stopwatch()..start();
    while (done(c) == 0) {
      if (waited.elapsed > const Duration(seconds: 20)) {
        fail('the thread never finished its call');
      }
      await Future<void>.delayed(const Duration(milliseconds: 1));
    }
  }

  /// [c] made on a thread of its own while this isolate is inside a call
  /// into the host that waits for that thread.
  void fromThreadWhileInside(Pointer<Void> c) {
    gateEnter();
    final finished = run(c, 4000);
    gateLeave();
    expect(finished, 1, reason: 'the thread was not refused at once');
    expect(elapsedMs(c), lessThan(1000));
  }
}

/// The fixture's directory, built once with `CC` or the first of clang and
/// cc found; null without a C compiler.
final String? _fixtureDir = () {
  final named = Platform.environment['CC'] ?? '';
  final compilers = named.isNotEmpty
      ? [named]
      : ['clang', r'C:\Program Files\LLVM\bin\clang.exe', 'cc'];
  final out = scratchDir('guatiao-dart-gate-');
  for (final cc in compilers) {
    try {
      final result = Process.runSync(cc, [
        '-shared',
        '-std=c11',
        if (!Platform.isWindows) ...['-fPIC', '-pthread'],
        '-I',
        repoPath(['crates', 'guatiao', 'include']),
        '-o',
        '${out.path}${Platform.pathSeparator}${dllFilename('gate_threads')}',
        repoPath([
          'bindings',
          'dart',
          'guatiao',
          'test',
          'fixtures',
          'gate_threads.c',
        ]),
      ]);
      if (result.exitCode != 0) throw StateError('${result.stderr}');
      return out.path;
    } on ProcessException {
      if (named.isNotEmpty) rethrow;
    }
  }
  out.deleteSync();
  return null;
}();

/// The function in [table]'s slot at [offset].
Pointer<Void> _slotAt(Pointer<Void> table, int offset) =>
    (table.cast<Uint8>() + offset).cast<Pointer<Void>>().value;

/// What a provider offered through a Dart library hands a host.
final class _Offered {
  _Offered(this.library, this.info);

  final Library library;
  final Pointer<guatiao_provider_info> info;

  Pointer<Void> get available => info.ref.available.cast();
  Pointer<Void> get create => info.ref.create.cast();
  Pointer<Void> get destroy => info.ref.destroy.cast();
}

_Offered _offer() {
  final library = Library(
    'gate_test',
    '1.0.0',
    offers: [
      Offer.configured(
        Tally.new,
        named: 'tally',
        kinds: [Counter.kind],
        schema: {
          'type': 'object',
          'properties': {
            'from': {'type': 'integer'},
          },
        },
        available: () => null,
      ),
    ],
  );
  return _Offered(
    library,
    library.info.ref.providers.ptr.cast<guatiao_provider_info>(),
  );
}

/// Builds a counter in an isolate of its own, which then exits: its `count`
/// and `ctx`, as addresses.
Future<(int, int)> _servedByAnIsolateThatWent() => Isolate.run(() {
  final tally = Tally();
  final table = Counter.kind.tableFor(tally);
  final fn = _slotAt(table, Counter.kind.offsetOf(0));
  return (fn.address, hold(tally));
});

void main() {
  setUpAll(setUpLibrary);

  late _Host host;
  setUpAll(() {
    final dir = _fixtureDir;
    if (dir == null) return;
    host = _Host(
      DynamicLibrary.open(
        '$dir${Platform.pathSeparator}${dllFilename('gate_threads')}',
      ),
    );
  });

  String? noCompiler() => _fixtureDir == null ? 'no C compiler: set CC' : null;

  group("the isolate's own thread", () {
    for (final inside in [false, true]) {
      final where = inside ? 'inside a call out' : 'between calls';
      test('every shape is answered directly, $where', () {
        void make(Pointer<Void> c) {
          if (inside) gateEnter();
          host.here(c);
          if (inside) gateLeave();
          expect(host.done(c), 1);
        }

        final tally = Tally();
        final counted = host.call(
          _count,
          _slotAt(Counter.kind.tableFor(tally), Counter.kind.offsetOf(0)),
          Pointer.fromAddress(hold(tally)),
        );
        make(counted);
        expect((host.status(counted), host.out(counted)), (0, 1));

        final ear = Ear();
        final table = Listener.kind.tableFor(ear);
        final ctx = Pointer<Void>.fromAddress(hold(ear));
        final heard = host.call(
          _heard,
          _slotAt(table, Listener.kind.offsetOf(0)),
          ctx,
        );
        make(heard);
        expect(host.status(heard), 0);
        expect(ear.said, ['from a thread']);
        final live = liveObjects();
        make(host.call(_destroy, _slotAt(table, 8), ctx));
        expect(
          ear.disposed,
          isTrue,
          reason: 'a destroy on this thread runs at once',
        );
        expect(liveObjects(), live - 1);

        final offered = _offer();
        final asked = host.call(
          _available,
          offered.available,
          offered.info.ref.ctx,
        );
        make(asked);
        expect(host.status(asked), 1);
        final config = Value.fromDart({'from': 41});
        addTearDown(config.close);
        final created = host.call(
          _create,
          offered.create,
          offered.info.ref.ctx,
          config.pointer.cast(),
        );
        make(created);
        expect(host.status(created), 0);
        expect(offered.library.liveInstances(), 1);
        make(
          host.call(
            _destroyInstance,
            offered.destroy,
            offered.info.ref.ctx,
            host.made(created),
          ),
        );
        expect(offered.library.liveInstances(), 0);
      }, skip: noCompiler());
    }
  });

  group('another thread', () {
    String? skip() =>
        noCompiler() ?? (hasGate ? null : 'the library has no gate');

    test('is answered between calls', () async {
      final tally = Tally();
      final counted = host.call(
        _count,
        _slotAt(Counter.kind.tableFor(tally), Counter.kind.offsetOf(0)),
        Pointer.fromAddress(hold(tally)),
      );
      await host.fromThread(counted);
      expect((host.status(counted), host.out(counted)), (0, 1));

      final ear = Ear();
      final table = Listener.kind.tableFor(ear);
      final ctx = Pointer<Void>.fromAddress(hold(ear));
      final heard = host.call(
        _heard,
        _slotAt(table, Listener.kind.offsetOf(0)),
        ctx,
      );
      await host.fromThread(heard);
      expect(host.status(heard), 0);
      expect(ear.said, ['from a thread']);
      await host.fromThread(host.call(_destroy, _slotAt(table, 8), ctx));
      await pumpEventQueue();
      expect(ear.disposed, isTrue);

      final offered = _offer();
      final asked = host.call(
        _available,
        offered.available,
        offered.info.ref.ctx,
      );
      await host.fromThread(asked);
      expect(host.status(asked), 1);
      final config = Value.fromDart({'from': 41});
      addTearDown(config.close);
      final created = host.call(
        _create,
        offered.create,
        offered.info.ref.ctx,
        config.pointer.cast(),
      );
      await host.fromThread(created);
      expect(host.status(created), 0);
      expect(offered.library.liveInstances(), 1);
      final instance = host.made(created);
      final remote = Counter.kind.remote(
        Counter.kind.tableForType<Tally>(),
        Counter.kind.tableSize,
        instance,
      );
      expect(
        remote.count(),
        42,
        reason: 'the instance was built from its configuration',
      );
      await host.fromThread(
        host.call(
          _destroyInstance,
          offered.destroy,
          offered.info.ref.ctx,
          instance,
        ),
      );
      expect(offered.library.liveInstances(), 0);
    }, skip: skip());

    test(
      'is refused at once while the isolate is inside the call that waits for it, '
      'and a destroy arrives once the isolate is free',
      () async {
        final tally = Tally();
        final counted = host.call(
          _count,
          _slotAt(Counter.kind.tableFor(tally), Counter.kind.offsetOf(0)),
          Pointer.fromAddress(hold(tally)),
        );
        host.fromThreadWhileInside(counted);
        expect(host.status(counted), _busy);
        expect(tally.n, 0);

        final ear = Ear();
        final table = Listener.kind.tableFor(ear);
        final ctx = Pointer<Void>.fromAddress(hold(ear));
        final heard = host.call(
          _heard,
          _slotAt(table, Listener.kind.offsetOf(0)),
          ctx,
        );
        host.fromThreadWhileInside(heard);
        expect(host.status(heard), _busy);
        expect(ear.said, isEmpty);
        host.fromThreadWhileInside(host.call(_destroy, _slotAt(table, 8), ctx));
        expect(
          ear.disposed,
          isFalse,
          reason: 'the isolate is busy: the destroy waits for it',
        );
        await pumpEventQueue();
        expect(
          ear.disposed,
          isTrue,
          reason: 'the destroy arrived once the isolate was free',
        );

        final offered = _offer();
        final asked = host.call(
          _available,
          offered.available,
          offered.info.ref.ctx,
        );
        host.fromThreadWhileInside(asked);
        expect(host.status(asked), 0, reason: 'refused: false');
        final config = Value.fromDart({'from': 41});
        addTearDown(config.close);
        final created = host.call(
          _create,
          offered.create,
          offered.info.ref.ctx,
          config.pointer.cast(),
        );
        host.fromThreadWhileInside(created);
        expect(host.status(created), _busy);
        expect(host.made(created), nullptr);
        expect(offered.library.liveInstances(), 0);
      },
      skip: skip(),
    );

    test('is refused once the isolate that served it has gone', () async {
      final (fn, ctx) = await _servedByAnIsolateThatWent();
      final counted = host.call(
        _count,
        Pointer.fromAddress(fn),
        Pointer.fromAddress(ctx),
      );
      await host.fromThread(counted);
      expect(host.status(counted), _busy);
      expect(
        host.elapsedMs(counted),
        lessThan(1000),
        reason: 'refused, not timed out',
      );
    }, skip: skip());
  });
}
