// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// `guatiao_status`: what an entry point reports.
enum Status {
  ok(0),
  badValue(7),
  allocFailed(8),
  wrongKind(9),
  notFound(10),
  nullArgument(11),
  gone(12),
  unsupported(13),
  busy(14),
  refused(15),
  internalError(100);

  const Status(this.code);

  /// The number the C ABI carries.
  final int code;

  /// The status `code` names, or `null` when this binding does not know it.
  static Status? fromCode(int code) {
    for (final status in Status.values) {
      if (status.code == code) return status;
    }
    return null;
  }
}

/// One failing `guatiao_status`.
///
/// [code] is the raw number; [status] is `null` for a code this binding
/// does not know. [message] carries a provider's own words when the call
/// produced any.
class GuatiaoException implements Exception {
  GuatiaoException(this.code, [this.message = '']);

  final int code;
  final String message;

  Status? get status => Status.fromCode(code);

  @override
  String toString() {
    final name = status?.name ?? 'status $code';
    return message.isEmpty
        ? 'GuatiaoException: $name'
        : 'GuatiaoException: $name: $message';
  }
}

class BadValue extends GuatiaoException {
  BadValue(super.code, [super.message]);
}

/// One secret and the destination that binds it. Both are paths, never a
/// value.
final class Bound {
  const Bound(this.key, [this.by]);

  /// The secret's path, `relays[0].key`.
  final String key;

  /// The path of the destination that changed, `relays[0].url`; `null`
  /// where nothing is stored for the placeholder.
  final String? by;

  @override
  bool operator ==(Object other) =>
      other is Bound && other.key == key && other.by == by;

  @override
  int get hashCode => Object.hash(key, by);

  @override
  String toString() => by == null
      ? "'$key' (nothing is stored for it)"
      : "'$key' ('$by' changed)";
}

/// One place a value holds a secret, or something nothing describes. A path
/// and a flag, never a value.
final class SecretPlace {
  const SecretPlace(this.key, this.declared);

  /// The place's path, `relays[0].key`; empty for the whole value.
  final String key;

  /// `true` where the schema marks a secret; `false` where nothing describes
  /// the value, which may be no secret at all.
  final bool declared;

  @override
  bool operator ==(Object other) =>
      other is SecretPlace && other.key == key && other.declared == declared;

  @override
  int get hashCode => Object.hash(key, declared);

  @override
  String toString() => declared ? "'$key' (declared)" : "'$key' (not declared)";
}

/// The secrets `unredact` would not put back.
class SecretsRefused extends BadValue {
  SecretsRefused(Iterable<Bound> refused)
    : this._(List<Bound>.unmodifiable(refused));

  SecretsRefused._(this.refused)
    : super(
        Status.badValue.code,
        'these secrets have to be typed again: ${refused.join(', ')}',
      );

  /// Each one to type again, in the document's order.
  final List<Bound> refused;
}

/// The `[{key, by}]` a refusal or a comparison wrote, as plain Dart. Not
/// part of the package's API.
List<Bound> boundsFrom(Object? list) => [
  for (final item in (list! as List).cast<Map<Object?, Object?>>())
    Bound(item['key']! as String, item['by'] as String?),
];

/// The `[{key, declared}]` `secretPlaces` wrote, as plain Dart. Not part of
/// the package's API.
List<SecretPlace> secretPlacesFrom(Object? list) => [
  for (final item in (list! as List).cast<Map<Object?, Object?>>())
    SecretPlace(item['key']! as String, item['declared']! as bool),
];

class AllocFailed extends GuatiaoException {
  AllocFailed(super.code, [super.message]);
}

class WrongKind extends GuatiaoException {
  WrongKind(super.code, [super.message]);
}

class NotFound extends GuatiaoException {
  NotFound(super.code, [super.message]);
}

class NullArgument extends GuatiaoException {
  NullArgument(super.code, [super.message]);
}

/// Not now: something the call needs is still in use.
class Busy extends GuatiaoException {
  Busy(super.code, [super.message]);
}

/// The host's check refused a file a library asked it to read.
class CheckRefused extends GuatiaoException {
  CheckRefused(super.code, [super.message]);
}

/// What was asked is not something the other side offers.
class Unsupported extends GuatiaoException {
  Unsupported(super.code, [super.message]);
}

class Gone extends GuatiaoException {
  Gone(super.code, [super.message]);
}

class InternalError extends GuatiaoException {
  InternalError(super.code, [super.message]);
}

/// The exception a failing [code] is, with [message]. Not part of the
/// package's API.
GuatiaoException statusException(int code, String message) {
  switch (Status.fromCode(code)) {
    case Status.badValue:
      return BadValue(code, message);
    case Status.allocFailed:
      return AllocFailed(code, message);
    case Status.wrongKind:
      return WrongKind(code, message);
    case Status.notFound:
      return NotFound(code, message);
    case Status.nullArgument:
      return NullArgument(code, message);
    case Status.gone:
      return Gone(code, message);
    case Status.unsupported:
      return Unsupported(code, message);
    case Status.busy:
      return Busy(code, message);
    case Status.refused:
      return CheckRefused(code, message);
    case Status.internalError:
      return InternalError(code, message);
    case Status.ok:
    case null:
      return GuatiaoException(code, message);
  }
}

/// Throws unless `code` is `GUATIAO_OK`.
void checkStatus(int code, [String message = '']) {
  if (code == Status.ok.code) return;
  throw statusException(code, message);
}
