// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'dart:async';
import 'dart:convert';
import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'bindings.g.dart';
import 'errors.dart';
import 'kind_runtime.dart' show statusOf, writeProviderError;
import 'library.dart' as native;
import 'status.dart';
import 'value.dart' show strOf;
import 'verify_types.dart';

typedef _CheckC =
    Uint32 Function(
      Pointer<Void>,
      Pointer<guatiao_checked>,
      Pointer<guatiao_provider_error>,
    );
typedef _ReleaseC = Void Function(Pointer<Void>);

int _live = 0;

/// How many settings still hold their callbacks: one per registry until it
/// releases it. For this package's own tests.
int verifyStatesLive() => _live;

/// Sets (or, with a null [check], clears) [registry]'s check: the callbacks
/// stay registered for as long as the core keeps the setting and are closed
/// after it releases it.
void setVerify(
  Pointer<guatiao_registry> registry,
  Check? check,
  Placement placement,
  Set<Weakening> allow,
  String? dir,
) {
  final core = native.core();
  core.require('guatiao_registry_set_verify', feature: 'load');
  if (check == null) {
    checkStatus(core.bindings.guatiao_registry_set_verify(registry, nullptr));
    return;
  }
  var bits = 0;
  for (final weakening in allow) {
    bits |= weakening.code;
  }

  late final NativeCallable<_CheckC> checkCall;
  late final NativeCallable<_ReleaseC> releaseCall;
  checkCall = NativeCallable<_CheckC>.isolateLocal((
    Pointer<Void> _,
    Pointer<guatiao_checked> checked,
    Pointer<guatiao_provider_error> err,
  ) {
    try {
      final c = checked.ref;
      final shown = Checked(
        Role.values.firstWhere((r) => r.code == c.role),
        utf8.decode(c.path.ptr.asTypedList(c.path.len)),
        c.len == 0
            ? Uint8List(0)
            : Uint8List.fromList(c.bytes.asTypedList(c.len)),
        Uint8List.fromList(c.sha256.asTypedList(32)),
      );
      check(shown);
      return Status.ok.code;
    } on Object catch (e) {
      var (status, message) = statusOf(e);
      if (status == Status.internalError.code) {
        status = Status.refused.code;
        message = e is Error || e is Exception ? e.toString() : '$e';
      }
      if (err != nullptr) writeProviderError(err, status, message);
      return status;
    }
  }, exceptionalReturn: 100)..keepIsolateAlive = false;
  releaseCall = NativeCallable<_ReleaseC>.isolateLocal((Pointer<Void> _) {
    _live -= 1;
    // Not inside the call that is running: close once it returns.
    scheduleMicrotask(() {
      checkCall.close();
      releaseCall.close();
    });
  })..keepIsolateAlive = false;

  final setting = calloc<guatiao_verify>();
  final arena = Arena();
  try {
    setting.ref
      ..struct_size = sizeOf<guatiao_verify>()
      ..placement = placement.code
      ..allow = bits
      ..dir = strOf(arena, dir ?? '').ref
      ..ctx = nullptr
      ..check = checkCall.nativeFunction
      ..release = releaseCall.nativeFunction
      // GUATIAO_VERIFY_SAME_THREAD: an isolate-local callback aborts when
      // called off its isolate's thread, so the core refuses such a read.
      ..flags = 1;
    _live += 1;
    final status = core.bindings.guatiao_registry_set_verify(registry, setting);
    if (status != Status.ok.code) {
      // Nothing was kept and nothing released: the callbacks go now.
      _live -= 1;
      checkCall.close();
      releaseCall.close();
    }
    checkStatus(status);
  } finally {
    arena.releaseAll();
    calloc.free(setting);
  }
}
