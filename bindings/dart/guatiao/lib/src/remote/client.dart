// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What the typed classes `dart run guatiao:kind --remote` writes stand on:
// a method per slot over a [RemoteCallee], the arguments and answers
// converted exactly as the callee's own `call` does.

import 'link.dart';

/// A kind's typed handle over a peer's table or object: the generated
/// subclass has a method per slot, each a [Future].
abstract base class KindClient {
  /// A client over [callee]; [kindName] is the kind the subclass is for.
  KindClient(this.callee, String kindName) {
    if (callee.kind.name != kindName) {
      throw ArgumentError(
        'a `$kindName` client over a `${callee.kind.name}` table or object',
      );
    }
  }

  /// What its calls go to.
  final RemoteCallee callee;

  /// Whether the far side fills [slot] (its description's name, as
  /// `greet_into`).
  bool has(String slot) => callee.has(slot);

  /// How many of the kind's generations the far table declares: 1 for one
  /// built as the kind was born.
  int get generations => callee.generations;

  /// Calls [slot]; a [KindClient] among [args] is handed as the object it
  /// holds. What generated methods call.
  Future<Object?> invoke(String slot, List<Object?> args) =>
      callee.call(slot, [for (final a in args) a is KindClient ? a.callee : a]);

  /// [answer] as an `int`: an integer past what an `int` holds exactly
  /// (the wire gives a `BigInt`) is a [RangeError] naming the way round.
  static int int64(Object? answer) {
    if (answer is int) return answer;
    if (answer is BigInt && answer.isValidInt) return answer.toInt();
    throw RangeError(
      '$answer does not fit an int here; call the slot through '
      'RemoteCallee.call, which answers a BigInt',
    );
  }

  /// [answer] as the peer's object; this side's own, handed back, is a
  /// [StateError].
  static RemoteObject object(Object? answer) {
    if (answer is RemoteObject) return answer;
    throw StateError('the slot answered $answer, not an object of the peer');
  }
}

/// A [KindClient] over an object the peer holds.
abstract base class ObjectClient extends KindClient {
  ObjectClient(RemoteObject super.callee, super.kindName);

  /// The object it calls.
  RemoteObject get object => callee as RemoteObject;

  /// Whether it can still be called.
  bool get alive => object.alive;

  /// Lets the object go; the peer drops it. Idempotent.
  void release() => object.release();
}
