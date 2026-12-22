// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// This isolate's gate: every function pointer it serves to a host is put
/// behind a function of the same C signature that any thread may call,
/// when the library exports `guatiao_gate_new` (`guatiao_gate.h`). Without
/// it every pointer is served as it is, and only this isolate's own thread
/// may call one.
library;

import 'dart:ffi';

import 'package:ffi/ffi.dart';

import 'bindings.g.dart' show guatiao_str;
import 'library.dart' as native;
import 'value.dart' show strOf;

/// How long a call from another thread waits for this isolate to take it
/// before it is refused with `GUATIAO_ERR_BUSY`.
const Duration gateTimeout = Duration(seconds: 5);

/// How long this isolate may stay inside one call into foreign code before
/// a call from another thread that wants an answer is refused: the isolate
/// may be waiting for that very thread.
const Duration gateGrace = Duration(milliseconds: 20);

/// `DartApi` of `dart_api_dl.h`: what `NativeApi.initializeApiDLData`
/// points at.
final class _DartApi extends Struct {
  @Int()
  external int major;
  @Int()
  external int minor;
  external Pointer<_DartApiEntry> functions;
}

/// `DartApiEntry`: a name and its function; a null name ends the list.
final class _DartApiEntry extends Struct {
  external Pointer<Utf8> name;
  external Pointer<Void> function;
}

typedef _NewC =
    Pointer<Void> Function(
      Pointer<Void> current,
      Pointer<Void> post,
      Uint32 timeoutMs,
      Uint32 graceMs,
    );
typedef _NewD = Pointer<Void> Function(Pointer<Void>, Pointer<Void>, int, int);
typedef _WrapC =
    Pointer<Void> Function(Pointer<Void>, Pointer<Void>, guatiao_str);
typedef _WrapD =
    Pointer<Void> Function(Pointer<Void>, Pointer<Void>, guatiao_str);
typedef _OneC = Void Function(Pointer<Void>);
typedef _OneD = void Function(Pointer<Void>);

/// The gate, made once; closed by its finalizer when the isolate goes.
final class _Gate implements Finalizable {
  _Gate(this.handle, this._wrap, this._enter, this._leave);

  final Pointer<Void> handle;
  final _WrapD _wrap;
  final _OneD _enter;
  final _OneD _leave;

  /// Each target and signature wrapped once: a wrapped function is kept
  /// for the process.
  final Map<(int, String), Pointer<Void>> _wrapped = {};

  Pointer<Void> wrap(Pointer<Void> target, String signature) =>
      _wrapped.putIfAbsent((target.address, signature), () {
        final made = using(
          (arena) => _wrap(handle, target, strOf(arena, signature).ref),
        );
        if (made == nullptr) {
          throw ArgumentError.value(
            signature,
            'signature',
            'the gate does not read this signature',
          );
        }
        return made;
      });
}

_Gate? _gate;
bool _sought = false;

/// `Dart_CurrentIsolate`, from the API table the VM hands every native
/// library, never by looking a symbol up in the executable.
Pointer<Void> _currentIsolate() {
  final api = NativeApi.initializeApiDLData.cast<_DartApi>();
  for (var entry = api.ref.functions; ; entry += 1) {
    final name = entry.ref.name;
    if (name == nullptr) return nullptr;
    if (name.toDartString() == 'Dart_CurrentIsolate') {
      return entry.ref.function;
    }
  }
}

/// This isolate's gate, made on first use; null when the library has none.
_Gate? _made() {
  if (_sought) return _gate;
  _sought = true;
  final lib = native.core();
  if (!lib.provides('guatiao_gate_new')) return null;
  final current = _currentIsolate();
  if (current == nullptr) return null;
  final dylib = lib.library;
  final run = dylib.lookupFunction<_OneC, _OneD>('guatiao_gate_run');
  // Runs a call another thread posted, from the event loop; it does not
  // keep the isolate alive, and goes with it.
  final post = NativeCallable<_OneC>.listener(run)..keepIsolateAlive = false;
  final handle = dylib.lookupFunction<_NewC, _NewD>('guatiao_gate_new')(
    current,
    post.nativeFunction.cast(),
    gateTimeout.inMilliseconds,
    gateGrace.inMilliseconds,
  );
  if (handle == nullptr) {
    post.close();
    return null;
  }
  final gate = _Gate(
    handle,
    dylib.lookupFunction<_WrapC, _WrapD>('guatiao_gate_wrap'),
    dylib.lookupFunction<_OneC, _OneD>('guatiao_gate_enter', isLeaf: true),
    dylib.lookupFunction<_OneC, _OneD>('guatiao_gate_leave', isLeaf: true),
  );
  // The gate is kept for the isolate, so this runs when the isolate shuts
  // down: callers waiting, and later ones, are refused from then on.
  NativeFinalizer(
    dylib.lookup<NativeFunction<_OneC>>('guatiao_gate_close'),
  ).attach(gate, handle);
  return _gate = gate;
}

/// Whether the library has a gate: a table this isolate serves answers a
/// call from any thread.
bool get hasGate => _made() != null;

/// [target], a function of [signature] (`guatiao_gate.h`'s letters) bound
/// to this isolate, as a function any thread may call; [target] itself
/// when the library has no gate.
Pointer<Void> gated(Pointer<Void> target, String signature) {
  if (target == nullptr) return target;
  final gate = _made();
  return gate == null ? target : gate.wrap(target, signature);
}

/// This isolate is about to call foreign code that may reach a provider it
/// serves: until [gateLeave], a call from another thread that answers
/// something waits no longer than [gateGrace].
void gateEnter() {
  final gate = _gate;
  if (gate != null) gate._enter(gate.handle);
}

/// The foreign code [gateEnter] announced has returned.
void gateLeave() {
  final gate = _gate;
  if (gate != null) gate._leave(gate.handle);
}

/// [call], a call into foreign code that may reach a provider this isolate
/// serves, between [gateEnter] and [gateLeave].
T outgoing<T>(T Function() call) {
  final gate = _gate;
  if (gate == null) return call();
  gate._enter(gate.handle);
  try {
    return call();
  } finally {
    gate._leave(gate.handle);
  }
}
