// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import '../status.dart';

/// How many of [kind]'s generations a far table that says [count] declares:
/// all of them past the kind's own, or when it says none.
int generationsDeclared(RemoteKind kind, Object? count) {
  final all = kind.generations.length + 1;
  return count is int && count >= 1 && count < all ? count : all;
}

/// A kind as a peer's catalog describes it: each slot's arguments and
/// answer, which type a call's bytes.
final class RemoteKind {
  RemoteKind._(this.name, this.object, this.slots, this.doc, this.generations);

  /// Reads one kind's description (the format of "A kind, described" in
  /// guatiao's encodings), as a catalog's `kinds` holds it. Throws
  /// [BadValue] for one that is not a kind.
  factory RemoteKind.fromDescription(Object? description) {
    final d = _map(description, 'a kind description');
    final name = _text(d, 'name', 'a kind');
    final slots = <RemoteSlot>[];
    final listed = d['slots'];
    if (listed is! List) throw _bad('kind `$name`: `slots` is not a list');
    for (var i = 0; i < listed.length; i++) {
      slots.add(RemoteSlot._of(listed[i], i, name));
    }
    final doc = d['doc'];
    final hashes = d['generations'] ?? const <Object?>[];
    if (hashes is! List || hashes.any((h) => h is! int)) {
      throw _bad('kind `$name`: `generations` is not a list of hashes');
    }
    return RemoteKind._(
      name,
      d['object'] == true,
      List.unmodifiable(slots),
      doc is String ? doc : null,
      List.unmodifiable(hashes.cast<int>()),
    );
  }

  /// What a provider lists and a call is typed by.
  final String name;

  /// An object kind: its values are objects a call hands or lends.
  final bool object;

  /// Every slot, in table order.
  final List<RemoteSlot> slots;

  final String? doc;

  /// The hash of each generation after the first, for a kind that grew.
  final List<int> generations;

  /// The slot called [name]; throws [NotFound] when the kind has none.
  RemoteSlot slot(String name) {
    for (final s in slots) {
      if (s.name == name) return s;
    }
    throw NotFound(
      Status.notFound.code,
      'the kind `${this.name}` has no slot `$name`',
    );
  }

  @override
  String toString() => 'RemoteKind($name)';
}

/// One slot of a [RemoteKind].
final class RemoteSlot {
  RemoteSlot._(
    this.name,
    this.index,
    this.required,
    this.fallible,
    this.args,
    this.answer,
    this.since,
  );

  factory RemoteSlot._of(Object? description, int index, String kind) {
    final at = 'kind `$kind`, slot $index';
    final d = _map(description, at);
    final name = _text(d, 'name', at);
    final listed = d['args'] ?? const <Object?>[];
    if (listed is! List) throw _bad('$at: `args` is not a list');
    final args = [
      for (var i = 0; i < listed.length; i++)
        RemoteArg._of(listed[i], '$at, argument $i'),
    ];
    final answer = d['answer'];
    return RemoteSlot._(
      name,
      index,
      d['required'] == true,
      d['fallible'] == true,
      List.unmodifiable(args),
      answer == null ? null : RemoteAnswer._of(answer, '$at, answer'),
      switch (d['since']) {
        final int n => n,
        _ => 0,
      },
    );
  }

  /// Its field in the table.
  final String name;

  /// Its index in the kind: what a CALL names.
  final int index;

  /// A slot every table fills, not null.
  final bool required;

  /// It can refuse.
  final bool fallible;

  /// Its arguments, in order.
  final List<RemoteArg> args;

  /// Its answer; `null` when it answers nothing.
  final RemoteAnswer? answer;

  /// The generation of the kind it was added in: 0 for one the kind was
  /// born with.
  final int since;

  @override
  String toString() => 'RemoteSlot($name)';
}

/// An argument of a [RemoteSlot].
final class RemoteArg {
  RemoteArg._(this.name, this.type, this.kind, this.pass, this.nullable);

  factory RemoteArg._of(Object? description, String at) {
    final d = _map(description, at);
    final pass = d['pass'];
    return RemoteArg._(
      d['name'] is String ? d['name'] as String : '',
      _text(d, 'type', at),
      d['kind'] is String ? d['kind'] as String : null,
      pass is String ? pass : 'borrowed',
      d['nullable'] == true,
    );
  }

  final String name;

  /// `bool`, `i8` ... `u64`, `isize`, `usize`, `f32`, `f64`, `str`,
  /// `bytes`, `bytes_mut`, `value`, `map`, `list` or `object`.
  final String type;

  /// The object kind, for an `object`.
  final String? kind;

  /// `borrowed`, `taken` or `lent`.
  final String pass;

  /// A borrowed `value` that may be absent.
  final bool nullable;
}

/// What a [RemoteSlot] answers.
final class RemoteAnswer {
  RemoteAnswer._(this.type, this.kind);

  factory RemoteAnswer._of(Object? description, String at) {
    final d = _map(description, at);
    return RemoteAnswer._(
      _text(d, 'type', at),
      d['kind'] is String ? d['kind'] as String : null,
    );
  }

  /// A scalar's name, `text`, `value`, `map`, `list` or `object`.
  final String type;

  /// The object kind, for an `object`.
  final String? kind;
}

BadValue _bad(String why) => BadValue(Status.badValue.code, why);

Map<Object?, Object?> _map(Object? v, String at) {
  if (v is Map) return v;
  throw _bad('$at is not a map');
}

String _text(Map<Object?, Object?> d, String key, String at) {
  final v = d[key];
  if (v is String) return v;
  throw _bad('$at: `$key` is not text');
}
