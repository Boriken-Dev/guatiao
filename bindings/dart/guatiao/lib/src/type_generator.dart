// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'value.dart' if (dart.library.js_interop) 'web/value_web.dart' show Ref;

/// The Dart for the value classes a schema describes.
///
/// [schema] is a JSON Schema document as plain Dart (what `jsonDecode`
/// answers) or a [Ref] onto one; it is the vocabulary guatiao's `Schema`
/// derive writes: `properties` and `required`, `$defs` and local `$ref`,
/// `enum` with `x-enum-labels`, `oneOf` with `x-variant-tag`, `anyOf` or a
/// type list with `null` for an optional, `anyOf` of several kinds for an
/// untagged choice, `additionalProperties` for a map
/// and, beside `properties`, for a record's open keys, `x-sensitive`. The
/// root, and each entry of `$defs`, becomes a class (an object), an enum
/// (text with `enum`) or a sealed class (a variant). [name] is the root's
/// class, else its `title`.
///
/// A field is `Object?` where the schema accepts any value or a choice of
/// several kinds. A construct this does not read throws a [FormatException]
/// naming where it is (`#/properties/port`).
///
/// The text is not formatted: it starts with `// dart format off`.
String generateTypes(
  Object? schema, {
  String? name,
  String? source,
  String? command,
}) {
  final document = schema is Ref ? schema.toDart() : schema;
  if (document is! Map) {
    throw const FormatException('#: a schema document is a map');
  }
  return _Generator(
    document.cast<String, Object?>(),
  ).generate(name: name, source: source, command: command);
}

const _timePattern =
    r'^([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9](\.[0-9]{1,9})?$';
const _dateTimePattern =
    r'^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])[Tt]'
    r'([01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9](\.[0-9]{1,9})?$';

/// Words a field or a choice cannot be named: Dart's reserved words and
/// what the generated code itself holds.
const _reservedWords = {
  'assert', 'break', 'case', 'catch', 'class', 'const', 'continue', //
  'default', 'do', 'else', 'enum', 'extends', 'false', 'final', 'finally',
  'for', 'if', 'in', 'is', 'new', 'null', 'rethrow', 'return', 'super',
  'switch', 'this', 'throw', 'true', 'try', 'var', 'void', 'while', 'with',
};
const _generatedMembers = {
  'toDart', 'toValue', 'fromDart', 'fromValue', 'toString', 'hashCode', //
  'runtimeType', 'noSuchMethod', 'g', 'time', 'guatiao',
};
const _enumMembers = {'wire', 'values', 'name', 'index'};

/// Names a field must not take as well: a class spells them in its members.
const _spelledInClasses = {'identical', 'override', 'int', 'bool', 'double'};

/// Names a class must not take: what the generated file imports.
const _takenTypes = {
  'Object', 'String', 'int', 'double', 'num', 'bool', 'List', 'Map', 'Set', //
  'Null', 'Never', 'Function', 'Type', 'Enum', 'Record', 'Iterable',
  'Future', 'Stream', 'Error', 'Exception', 'Comparable', 'Pattern', 'Match',
  'DateTime', 'Duration', 'BigInt', 'Uint8List', 'Symbol', 'Deprecated',
  'Override', 'Sink', 'Runes', 'StringBuffer', 'RegExp', 'Uri', 'Stopwatch',
};

final _i64Max = BigInt.parse('9223372036854775807');
final _i64Min = BigInt.parse('-9223372036854775808');

/// What a schema may say and still accept any value: words about it, and
/// the `x-` keys.
const _annotations = {
  'title',
  'description',
  'default',
  'examples',
  'deprecated',
  'readOnly',
  'writeOnly',
  r'$comment',
};

/// Whether the key [k] of a schema constrains no value.
bool _annotates(Object? k) =>
    _annotations.contains(k) || (k is String && k.startsWith('x-'));

/// Whether the schema [node] accepts any value: `true`, or a map that
/// constrains nothing.
bool _acceptsAny(Object? node) =>
    node == true || (node is Map && node.keys.every(_annotates));

/// What an arm of an `anyOf` may say and only narrow the `type` beside it.
const _narrowing = {
  'format',
  'pattern',
  'minLength',
  'maxLength',
  'minimum',
  'maximum',
  'exclusiveMinimum',
  'exclusiveMaximum',
  'multipleOf',
  'minItems',
  'maxItems',
  'minProperties',
  'maxProperties',
};

/// Whether the schema [node] marks what it describes as a secret.
bool _marksSecret(Object? node) =>
    node is Map && (node['x-sensitive'] == true || node['writeOnly'] == true);

/// Whether the `anyOf` of [s] only narrows the `type` beside it: no arm
/// names a kind of its own, as with the two formats of an IP address.
bool _onlyNarrows(Map<String, Object?> s) {
  final any = s['anyOf'];
  return s['type'] is String &&
      any is List &&
      any.isNotEmpty &&
      any.every(
        (arm) =>
            arm is Map &&
            arm.keys.every((k) => _narrowing.contains(k) || _annotates(k)),
      );
}

Never _refuse(String path, String why) => throw FormatException('$path: $why');

/// One type of the generated code: how it is spelled, read and written.
final class _Type {
  const _Type(
    this.dart,
    this.read,
    this.write, {
    this.inner,
    this.open = false,
    this.secret = false,
    this.veil,
  });

  /// Any value: plain Dart, as `Ref.toDart()` answers it.
  static final any = _Type(
    'Object?',
    'g.readAny',
    (v) => v,
    inner: _Type('Object', 'g.readAny', (v) => v, open: true),
    open: true,
  );

  /// The spelling, with its `?` when the type is nullable.
  final String dart;

  /// An expression: a `Reader` of this type.
  final String read;

  /// The expression writing the expression `v` of this type as plain Dart.
  final String Function(String v) write;

  /// The type without `null`, for a nullable one.
  final _Type? inner;

  /// Whether it holds a value no schema describes, which may be a secret:
  /// `toString` does not show it.
  final bool open;

  /// Whether its schema is marked secret: `toString` shows none of it.
  final bool secret;

  /// For a list or a map holding a secret at any depth: the function of the
  /// types library `toString` shows it through.
  final String? veil;

  bool get nullable => inner != null;

  /// This type, for a schema marked secret.
  _Type asSecret() => _Type(
    dart,
    read,
    write,
    inner: inner?.asSecret(),
    open: open,
    secret: true,
    veil: veil,
  );
}

final class _Field {
  _Field(this.name, this.key, this.type, this.required, this.doc) : open = null;

  /// The map of a record's open keys: it has no key of its own.
  _Field.openKeys(this.name, this.type, this.open)
    : key = '',
      required = true,
      doc = 'The keys the schema declares no name for, each with its value.';

  final String name;
  final String key;
  final _Type type;
  final bool required;
  final String? doc;

  /// Set on the open keys member alone.
  final _OpenKeys? open;

  /// Whether the Dart field is `T?`.
  bool get optional => !required || type.nullable;
}

/// What reading and writing the open keys of a record takes.
final class _OpenKeys {
  _OpenKeys(this.declared, this.read);

  /// The keys that are never open ones, as a Dart set literal.
  final String declared;

  /// An expression: the `Reader` of one open key's value.
  final String read;
}

final class _Generator {
  _Generator(this.root);

  final Map<String, Object?> root;
  final List<String?> _declarations = [];
  final Map<String, String> _names = {};
  final Map<String, _Type> _defTypes = {};
  /// The definitions being typed that make no class, each with how many
  /// untagged choices were being typed when it was entered.
  final Map<String, int> _building = {};
  var _choices = 0;
  var _fresh = 0;
  var _usesBytes = false;
  var _usesTime = false;

  late final Map<String, Object?> _defs = _readDefs();

  Map<String, Object?> _readDefs() {
    final defs = root[r'$defs'];
    if (defs == null) return const {};
    if (defs is! Map) _refuse(r'#/$defs', 'expected a map of schemas');
    return defs.cast<String, Object?>();
  }

  String generate({String? name, String? source, String? command}) {
    final title = root['title'];
    final rootName =
        name ?? (title is String && title.trim().isNotEmpty ? title : null);
    if (root.containsKey(r'$ref')) {
      typeOf(root, '#', rootName ?? 'Root');
    } else {
      if (rootName == null) {
        _refuse(
          '#',
          'the root has no `title` to name its class; pass a name '
              '(--name)',
        );
      }
      _requireNamed(root, '#');
      typeOf(root, '#', rootName);
    }
    for (final key in _defs.keys) {
      _defType(key);
    }
    final out = StringBuffer()
      ..writeln(
        '// GENERATED by `dart run guatiao:kind types`'
        '${source == null ? '' : ' from $source'}. DO NOT EDIT.',
      );
    if (command != null) out.writeln('// Regenerate: $command');
    out
      ..writeln()
      ..writeln('// dart format off')
      ..writeln()
      ..writeln(
        [
          if (_usesBytes) "import 'dart:typed_data';",
          '',
          "import 'package:guatiao/guatiao.dart' as guatiao;",
          if (_usesTime) "import 'package:guatiao/time.dart' as time;",
          "import 'package:guatiao/types.dart' as g;",
        ].join('\n').trimLeft(),
      )
      ..writeln()
      ..write(_declarations.whereType<String>().join('\n'));
    return out.toString();
  }

  /// The root must itself be something a class can be.
  void _requireNamed(Map<String, Object?> schema, String path) {
    if (_shapeOf(schema) == null) {
      _refuse(
        path,
        'the root must be an object, an enumeration or a variant, '
        'or a `\$ref` to one',
      );
    }
  }

  // ---- names -------------------------------------------------------------

  String _className(String raw, String path) {
    final words = RegExp(
      '[A-Za-z0-9]+',
    ).allMatches(raw).map((m) => m.group(0)!);
    final name = [
      for (final w in words) w[0].toUpperCase() + w.substring(1),
    ].join();
    if (name.isEmpty || !RegExp('^[A-Z]').hasMatch(name)) {
      _refuse(
        path,
        '`$raw` does not make a class name (it must start with a letter)',
      );
    }
    return name;
  }

  void _claim(String name, String path) {
    if (_takenTypes.contains(name)) {
      _refuse(path, '`$name` is a name the generated file cannot give a class');
    }
    final earlier = _names[name];
    if (earlier != null) {
      _refuse(path, 'the class `$name` is already made for $earlier');
    }
    _names[name] = path;
  }

  /// [raw] as a lowerCamelCase member name; [extra] are names it must not
  /// take.
  String _memberName(String raw, String path, Set<String> extra) {
    final words = RegExp(
      '[A-Za-z0-9]+',
    ).allMatches(raw).map((m) => m.group(0)!).toList();
    if (words.isEmpty) {
      _refuse(path, '`$raw` does not make a name');
    }
    final first = words.first;
    final head = first == first.toUpperCase()
        ? first.toLowerCase()
        : first[0].toLowerCase() + first.substring(1);
    var name =
        head +
        [
          for (final w in words.skip(1)) w[0].toUpperCase() + w.substring(1),
        ].join();
    if (RegExp('^[0-9]').hasMatch(name)) name = 'v$name';
    if (_reservedWords.contains(name) ||
        _generatedMembers.contains(name) ||
        extra.contains(name)) {
      name = '${name}_';
    }
    return name;
  }

  // ---- shapes ------------------------------------------------------------

  /// `object`, `enum` or `variant`, for a schema that is one, else null.
  String? _shapeOf(Map<String, Object?> s) {
    if (s.containsKey(r'$ref')) return null;
    if (s.containsKey('anyOf') && !_onlyNarrows(s)) return null;
    if (s['type'] is List) return null;
    if (s.containsKey('x-variant-tag') && s['oneOf'] is List) return 'variant';
    final choices = s['enum'];
    if (choices is List && s['type'] != 'object') return 'enum';
    if (s['type'] == 'object' &&
        s['properties'] is Map &&
        (s['properties'] as Map).isNotEmpty) {
      return 'object';
    }
    if (s['type'] == 'object' &&
        s['additionalProperties'] == false &&
        !s.containsKey('properties')) {
      return 'object';
    }
    return null;
  }

  _Type _defType(String key) {
    final cached = _defTypes[key];
    if (cached != null) return cached;
    final path = '#/\$defs/$key';
    final schema = _defs[key];
    if (schema is! Map) _refuse(path, 'expected a schema');
    final s = schema.cast<String, Object?>();
    final hint = _className(key, path);
    if (_shapeOf(s) == null) {
      final entered = _building[key];
      if (entered != null) {
        // A cycle through an untagged choice is read there as any value.
        if (_choices > entered) return _Type.any;
        _refuse(path, 'a reference cycle through no class');
      }
      _building[key] = _choices;
      try {
        return _defTypes[key] = typeOf(s, path, hint);
      } finally {
        _building.remove(key);
      }
    }
    return typeOf(s, path, hint, defName: key);
  }

  _Type _ref(Object? ref, String path) {
    if (ref is! String) _refuse(path, r'`$ref` is not text');
    if (ref == '#') {
      final earlier = _rootType;
      if (earlier == null) {
        _refuse(path, 'a reference to the root, which has no class');
      }
      return _marksSecret(root) ? earlier.asSecret() : earlier;
    }
    const prefix = r'#/$defs/';
    if (!ref.startsWith(prefix) || ref.substring(prefix.length).contains('/')) {
      _refuse(
        path,
        'only a local `\$ref` to `#/\$defs/Name` is read, not `$ref`',
      );
    }
    final key = ref
        .substring(prefix.length)
        .replaceAll('~1', '/')
        .replaceAll('~0', '~');
    if (!_defs.containsKey(key)) _refuse(path, '`$ref` names no definition');
    final type = _defType(key);
    // A class is one type wherever it is used; its mark is read here.
    return _marksSecret(_defs[key]) ? type.asSecret() : type;
  }

  _Type? _rootType;

  _Type _nullable(_Type t) {
    if (t.nullable) return t;
    final x = 'x${_fresh++}';
    return _Type(
      '${t.dart}?',
      'g.nullable(${t.read})',
      (v) => 'g.writeNullable($v, ($x) => ${t.write(x)})',
      inner: t,
      open: t.open,
      secret: t.secret,
      veil: t.veil,
    );
  }

  // ---- types -------------------------------------------------------------

  /// The type [node] describes; [hint] names a class made for it, and
  /// [defName] is set when it is the definition of `$defs` entry.
  _Type typeOf(Object? node, String path, String hint, {String? defName}) {
    final type = _unmarkedTypeOf(node, path, hint, defName: defName);
    return _marksSecret(node) ? type.asSecret() : type;
  }

  /// [typeOf], before what [node] marks as secret.
  _Type _unmarkedTypeOf(
    Object? node,
    String path,
    String hint, {
    String? defName,
  }) {
    if (_acceptsAny(node)) return _Type.any;
    if (node is! Map) _refuse(path, 'expected a schema');
    final s = node.cast<String, Object?>();

    if (s.containsKey(r'$ref')) return _ref(s[r'$ref'], path);
    final all = s['allOf'];
    if (all is List) {
      if (all.length != 1) {
        _refuse('$path/allOf', 'only an `allOf` of one schema is read');
      }
      return typeOf(all.single, '$path/allOf/0', hint, defName: defName);
    }

    final type = s['type'];
    if (type is List) {
      final others = type.where((t) => t != 'null').toList();
      if (others.length != 1) {
        _refuse(
          '$path/type',
          'a type list of ${others.length} types and `null` has no one type',
        );
      }
      final plain = {...s, 'type': others.single};
      final t = typeOf(plain, path, hint, defName: defName);
      return type.contains('null') ? _nullable(t) : t;
    }

    final any = s['anyOf'];
    if (any is List && !_onlyNarrows(s)) {
      final arms = <int>[];
      var hasNull = false;
      for (var i = 0; i < any.length; i++) {
        final arm = any[i];
        if (arm is Map && arm['type'] == 'null' && arm.length == 1) {
          hasNull = true;
        } else {
          arms.add(i);
        }
      }
      if (arms.isEmpty) {
        _refuse('$path/anyOf', 'an `anyOf` with no schema but `null`');
      }
      final t = arms.length == 1
          ? typeOf(
              any[arms.single],
              '$path/anyOf/${arms.single}',
              hint,
              defName: defName,
            )
          : _choice(any, arms, path, hint);
      return hasNull ? _nullable(t) : t;
    }
    if (s.containsKey('const')) {
      _refuse(path, 'a `const` outside a variant\'s tag is not read');
    }

    final shape = _shapeOf(s);
    if (shape == 'variant') return _variant(s, path, hint, defName);
    if (shape == 'enum') return _enum(s, path, hint, defName);
    if (shape == 'object') return _object(s, path, hint, defName);
    if (s.containsKey('oneOf')) {
      _refuse('$path/oneOf', 'a `oneOf` is read only with `x-variant-tag`');
    }
    if (s.containsKey('enum')) {
      _refuse('$path/enum', 'an `enum` of non-text choices is not read');
    }

    switch (type) {
      case 'string':
        return _string(s, path);
      case 'bytes':
        _usesBytes = true;
        return _Type('Uint8List', 'g.readBytes', (v) => v);
      case 'boolean':
        return _Type('bool', 'g.readBool', (v) => v);
      case 'integer':
        return _integer(s, path);
      case 'number':
        return _Type('double', 'g.readDouble', (v) => v);
      case 'array':
        return _list(s, path, hint);
      case 'object':
        return _map(s, path, hint);
      case 'null':
        _refuse(path, 'a schema that accepts only `null` has no type');
      case null:
        _refuse(path, 'a schema with no `type` has no type to write');
      default:
        _refuse('$path/type', 'the type `$type` is not read');
    }
  }

  /// The type of an untagged choice, the [arms] of the `anyOf` [any]: the
  /// one Dart type they all make, else any value. Every arm must be one this
  /// reads.
  _Type _choice(List<Object?> any, List<int> arms, String path, String hint) {
    // What typing the arms declares is dropped with them.
    final declared = _declarations.length;
    final names = _names.keys.toSet();
    final defTypes = _defTypes.keys.toSet();
    final rootType = _rootType;
    final usesBytes = _usesBytes;
    final usesTime = _usesTime;
    _choices++;
    final types = [
      for (final i in arms)
        typeOf(any[i], '$path/anyOf/$i', '${hint}Choice$i'),
    ];
    _choices--;
    final plain = [for (final t in types) t.inner ?? t];
    final first = plain.first;
    // `Object` is what an optional any value wraps.
    if (first.dart != 'Object' && plain.every((t) => t.dart == first.dart)) {
      // The arm with the most to hide speaks for all.
      final one = plain.firstWhere(
        (t) => t.secret,
        orElse: () =>
            plain.firstWhere((t) => t.veil != null, orElse: () => first),
      );
      return types.any((t) => t.nullable) ? _nullable(one) : one;
    }
    _declarations.length = declared;
    _names.removeWhere((name, _) => !names.contains(name));
    _defTypes.removeWhere((key, _) => !defTypes.contains(key));
    _rootType = rootType;
    _usesBytes = usesBytes;
    _usesTime = usesTime;
    return _Type.any;
  }

  _Type _string(Map<String, Object?> s, String path) {
    final format = s['format'];
    final pattern = s['pattern'];
    if (format == 'date') {
      _usesTime = true;
      return _Type(
        'time.PlainDate',
        "g.parsed('a date', time.PlainDate.parse)",
        (v) => '$v.toString()',
      );
    }
    if (format == 'date-time') {
      _usesTime = true;
      return _Type(
        'DateTime',
        "g.parsed('an instant', time.parseTimestamp)",
        (v) => 'time.formatTimestamp($v)',
      );
    }
    if (format == 'duration') {
      _usesTime = true;
      return _Type(
        'time.Span',
        "g.parsed('a calendar length', time.Span.parse)",
        (v) => '$v.toString()',
      );
    }
    if (pattern == _timePattern) {
      _usesTime = true;
      return _Type(
        'time.PlainTime',
        "g.parsed('a time of day', time.PlainTime.parse)",
        (v) => '$v.toString()',
      );
    }
    if (pattern == _dateTimePattern) {
      _usesTime = true;
      return _Type(
        'time.PlainDateTime',
        "g.parsed('a date and time', time.PlainDateTime.parse)",
        (v) => '$v.toString()',
      );
    }
    return _Type('String', 'g.readString', (v) => v);
  }

  _Type _integer(Map<String, Object?> s, String path) {
    BigInt? bound(Object? n) => switch (n) {
      BigInt b => b,
      num x when x.isFinite => BigInt.from(x),
      _ => null,
    };
    final low = bound(s['minimum']);
    final high = bound(s['maximum']);
    final wide =
        (low != null && (low < _i64Min || low > _i64Max)) ||
        (high != null && (high > _i64Max || high < _i64Min));
    return wide
        ? _Type('BigInt', 'g.readBigInt', (v) => v)
        : _Type('int', 'g.readInt', (v) => v);
  }

  _Type _list(Map<String, Object?> s, String path, String hint) {
    if (s.containsKey('prefixItems')) {
      _refuse('$path/prefixItems', 'a tuple has no Dart class');
    }
    final items = s.containsKey('items') ? s['items'] : true;
    final item = typeOf(items, '$path/items', '${hint}Item');
    final x = 'x${_fresh++}';
    final w = item.write(x);
    return _Type(
      'List<${item.dart}>',
      'g.listOf(${item.read})',
      (v) => w == x ? v : '[for (final $x in $v) $w]',
      open: item.open,
      veil: item.secret || item.veil != null ? 'g.hiddenList' : null,
    );
  }

  _Type _map(Map<String, Object?> s, String path, String hint) {
    final values = s['additionalProperties'] ?? true;
    if (values == false) {
      _refuse(path, 'an object with neither fields nor values has no type');
    }
    return _mapOf(typeOf(values, '$path/additionalProperties', '${hint}Value'));
  }

  /// A map of text keys to [item].
  _Type _mapOf(_Type item) {
    final e = 'e${_fresh++}';
    final w = item.write('$e.value');
    return _Type(
      'Map<String, ${item.dart}>',
      'g.mapOf(${item.read})',
      (v) => w == '$e.value' ? v : '{for (final $e in $v.entries) $e.key: $w}',
      open: item.open,
      veil: item.secret || item.veil != null ? 'g.hiddenMap' : null,
    );
  }

  // ---- declarations ------------------------------------------------------

  int _reserve() {
    _declarations.add(null);
    return _declarations.length - 1;
  }

  String? _doc(Map<String, Object?> s) {
    final text = s['description'] ?? s['title'];
    return text is String && text.trim().isNotEmpty ? text.trim() : null;
  }

  static String _docLines(String? text, String indent) {
    if (text == null) return '';
    return [
      for (final line in text.split(RegExp(r'\r?\n')))
        line.trim().isEmpty ? '$indent///' : '$indent/// ${line.trimRight()}',
    ].map((l) => '$l\n').join();
  }

  static String _lit(String text) =>
      "'${text.replaceAll(r'\', r'\\').replaceAll("'", r"\'").replaceAll(r'$', r'\$').replaceAll('\n', r'\n').replaceAll('\r', r'\r')}'";

  _Type _enum(
    Map<String, Object?> s,
    String path,
    String hint,
    String? defName,
  ) {
    final raw = s['enum'] as List;
    var hasNull = false;
    final choices = <String>[];
    for (var i = 0; i < raw.length; i++) {
      final c = raw[i];
      if (c == null) {
        hasNull = true;
      } else if (c is String) {
        choices.add(c);
      } else {
        _refuse('$path/enum/$i', 'a choice that is not text is not read');
      }
    }
    if (choices.isEmpty) _refuse('$path/enum', 'an enumeration with no choice');
    final className = _className(hint, path);
    _claim(className, path);
    final labels = s['x-enum-labels'];
    final used = <String, String>{};
    final lines = StringBuffer();
    for (var i = 0; i < choices.length; i++) {
      final choice = choices[i];
      final member = _memberName(
        choice.isEmpty ? 'empty' : choice,
        '$path/enum/$i',
        _enumMembers,
      );
      final earlier = used[member];
      if (earlier != null) {
        _refuse(
          '$path/enum/$i',
          '`$choice` and `$earlier` both make the name `$member`',
        );
      }
      used[member] = choice;
      final label = labels is Map ? labels[choice] : null;
      lines
        ..write(_docLines(label is String ? label : null, '  '))
        ..writeln(
          '  $member(${_lit(choice)})${i == choices.length - 1 ? ';' : ','}',
        );
    }
    final text = StringBuffer()
      ..write(_docLines(_doc(s), ''))
      ..writeln('enum $className {')
      ..write(lines)
      ..writeln()
      ..writeln('  const $className(this.wire);')
      ..writeln()
      ..writeln('  /// The text this choice is written as.')
      ..writeln('  final String wire;')
      ..writeln()
      ..writeln(
        '  /// Reads [value], a node of a value: refused when it is not one of',
      )
      ..writeln('  /// the choices.')
      ..writeln('  static $className fromValue(guatiao.Ref value) =>')
      ..writeln('      fromDart(value.toDart());')
      ..writeln()
      ..writeln('  /// Reads [plain], what `Ref.toDart()` answers, at [path].')
      ..writeln(
        "  static $className fromDart(Object? plain, [String path = r'\$']) =>",
      )
      ..writeln(
        '      g.choiceOf(values, (choice) => choice.wire)(plain, path);',
      )
      ..writeln()
      ..writeln('  /// This choice as a value.')
      ..writeln('  guatiao.Value toValue() => guatiao.Value.string(wire);')
      ..writeln('}');
    _declarations.add('$text');
    final type = _Type(className, '$className.fromDart', (v) => '$v.wire');
    if (defName != null) _defTypes[defName] = type;
    return hasNull ? _nullable(type) : type;
  }

  _Type _object(
    Map<String, Object?> s,
    String path,
    String hint,
    String? defName,
  ) {
    final className = _className(hint, path);
    _claim(className, path);
    final type = _Type(className, '$className.fromDart', (v) => '$v.toDart()');
    if (defName != null) _defTypes[defName] = type;
    if (path == '#') _rootType ??= type;
    final slot = _reserve();
    final fields = _fields(s, path, className, const {});
    _declarations[slot] = _classText(
      className,
      _doc(s),
      fields,
      base: null,
      tag: null,
    );
    return type;
  }

  List<_Field> _fields(
    Map<String, Object?> s,
    String path,
    String className,
    Set<String> skip,
  ) {
    final properties = ((s['properties'] as Map?) ?? const {})
        .cast<String, Object?>();
    final requiredKeys = s['required'];
    final required = <String>{
      if (requiredKeys is List) ...requiredKeys.whereType<String>(),
    };
    final seen = <String, String>{};
    final fields = <_Field>[];
    for (final MapEntry(key: key, value: schema) in properties.entries) {
      if (skip.contains(key)) continue;
      final here = '$path/properties/$key';
      final name = _memberName(key, here, _spelledInClasses);
      final earlier = seen[name];
      if (earlier != null) {
        _refuse(here, '`$key` and `$earlier` both make the field `$name`');
      }
      seen[name] = key;
      final type = typeOf(schema, here, className + _className(key, here));
      final map = schema is Map
          ? schema.cast<String, Object?>()
          : const <String, Object?>{};
      fields.add(
        _Field(name, key, type, required.contains(key), _doc(map)),
      );
    }
    final values = s['additionalProperties'];
    if (values != null && values != false) {
      final item = typeOf(
        values,
        '$path/additionalProperties',
        '${className}OpenValue',
      );
      fields.add(
        _Field.openKeys(
          _memberName('open_keys', path, seen.keys.toSet()),
          _mapOf(item),
          _OpenKeys(
            'const {${properties.keys.map(_lit).join(', ')}}',
            item.read,
          ),
        ),
      );
    }
    return fields;
  }

  /// A class: [base] is the sealed class it extends and [tag] the
  /// `(key, value)` an arm of a variant writes first.
  String _classText(
    String className,
    String? doc,
    List<_Field> fields, {
    required String? base,
    required (String, String)? tag,
  }) {
    final b = StringBuffer()
      ..write(_docLines(doc, ''))
      ..writeln(
        'final class $className${base == null ? '' : ' extends $base'} {',
      );
    if (fields.isEmpty) {
      b.writeln('  const $className();');
    } else {
      b.writeln('  const $className({');
      for (final f in fields) {
        b.writeln(
          f.open != null
              ? '    this.${f.name} = const {},'
              : '    ${f.required ? 'required ' : ''}this.${f.name},',
        );
      }
      b.writeln('  });');
    }
    b
      ..writeln()
      ..writeln(
        '  /// Reads [value], a node of a value: refused when a required',
      )
      ..writeln(
        '  /// field is missing or a field is not what the schema says.',
      )
      ..writeln('  factory $className.fromValue(guatiao.Ref value) =>')
      ..writeln('      $className.fromDart(value.toDart());')
      ..writeln()
      ..writeln('  /// Reads [plain], what `Ref.toDart()` answers, at [path].')
      ..writeln(
        "  factory $className.fromDart(Object? plain, [String path = r'\$']) {",
      )
      ..writeln('    final map = g.readMap(plain, path);');
    if (tag != null) {
      b.writeln(
        '    g.expectTag(map, ${_lit(tag.$1)}, ${_lit(tag.$2)}, path);',
      );
    }
    if (fields.isEmpty) {
      b.writeln('    return const $className();');
    } else {
      b.writeln('    return $className(');
      for (final f in fields) {
        final open = f.open;
        final call = open != null
            ? 'readOpenKeys'
            : f.required
            ? 'required'
            : 'optional';
        // `optional` answers `T?`: a nullable type is named, or the field's
        // own type would be read as `T`.
        final typeArgument = !f.required && f.type.nullable
            ? '<${f.type.dart}>'
            : '';
        final head = '      ${f.name}: g.$call$typeArgument(';
        final args = open != null
            ? ['map', open.declared, 'path', open.read]
            : ['map', _lit(f.key), 'path', f.type.read];
        final one = '$head${args.join(', ')}),';
        if (one.length <= 80) {
          b.writeln(one);
        } else {
          b.writeln(head);
          for (final a in args) {
            b.writeln('        $a,');
          }
          b.writeln('      ),');
        }
      }
      b.writeln('    );');
    }
    b.writeln('  }');
    for (final f in fields) {
      b.writeln();
      b.write(_docLines(f.doc, '  '));
      b.writeln(
        '  final ${f.optional ? _nullableSpelling(f.type) : f.type.dart} ${f.name};',
      );
    }
    b
      ..writeln()
      ..writeln('  /// This as plain Dart: a map of what is written.')
      ..writeln(
        '  ${base == null ? '' : '@override\n  '}Map<String, Object?> toDart() => {',
      );
    if (tag != null) b.writeln('    ${_lit(tag.$1)}: ${_lit(tag.$2)},');
    for (final f in fields) {
      final open = f.open;
      if (open != null) {
        final checked = 'g.checkOpenKeys(${f.name}, ${open.declared})';
        b.writeln('    ...${f.type.write(checked)},');
      } else if (f.required) {
        b.writeln('    ${_lit(f.key)}: ${f.type.write(f.name)},');
      } else {
        final inner = f.type.inner ?? f.type;
        final written = inner.write('v');
        b.writeln(
          written == 'v'
              ? '    ${_lit(f.key)}: ?${f.name},'
              : '    if (${f.name} case final v?) ${_lit(f.key)}: $written,',
        );
      }
    }
    b.writeln('  };');
    if (base == null) {
      b
        ..writeln()
        ..writeln('  /// This as a value.')
        ..writeln(
          '  guatiao.Value toValue() => guatiao.Value.fromDart(toDart());',
        );
    }
    b
      ..writeln()
      ..writeln('  @override')
      ..writeln('  bool operator ==(Object other) =>')
      ..writeln('      identical(this, other) ||')
      ..write('      other is $className');
    for (final f in fields) {
      // `other` is the parameter here.
      final mine = f.name == 'other' ? 'this.other' : f.name;
      b.write(' &&\n          g.equal($mine, other.${f.name})');
    }
    b
      ..writeln(';')
      ..writeln()
      ..writeln('  @override')
      ..writeln('  int get hashCode => g.hashAll([')
      ..writeln('    $className,');
    for (final f in fields) {
      b.writeln('    ${f.name},');
    }
    b
      ..writeln('  ]);')
      ..writeln()
      ..writeln('  @override')
      ..writeln('  String toString() =>')
      ..write("      '$className(");
    for (var i = 0; i < fields.length; i++) {
      final f = fields[i];
      final shown = f.type.secret
          ? '[sensitive]'
          : f.type.veil != null
          ? '\${${f.type.veil}(${f.name})}'
          : f.type.open
          ? '[any value]'
          : '\$${f.name}';
      b.write(
        "${i == 0 ? '' : "'\n      '"}${f.name}: $shown${i == fields.length - 1 ? '' : ', '}",
      );
    }
    b
      ..writeln(")';")
      ..writeln('}');
    return '$b';
  }

  static String _nullableSpelling(_Type t) =>
      t.nullable ? t.dart : '${t.dart}?';

  _Type _variant(
    Map<String, Object?> s,
    String path,
    String hint,
    String? defName,
  ) {
    final tagKey = s['x-variant-tag'];
    if (tagKey is! String) {
      _refuse('$path/x-variant-tag', 'expected the tag\'s key as text');
    }
    final base = _className(hint, path);
    _claim(base, path);
    final type = _Type(base, '$base.fromDart', (v) => '$v.toDart()');
    if (defName != null) _defTypes[defName] = type;
    if (path == '#') _rootType ??= type;
    final slot = _reserve();
    final arms = s['oneOf'] as List;
    final tags = <String>[];
    final armTexts = <String>[];
    final armClasses = <String>[];
    for (var i = 0; i < arms.length; i++) {
      final here = '$path/oneOf/$i';
      final arm = arms[i];
      if (arm is! Map) _refuse(here, 'expected a schema');
      final a = arm.cast<String, Object?>();
      final properties = a['properties'];
      final pinned = properties is Map ? properties[tagKey] : null;
      final value = pinned is Map ? pinned['const'] : null;
      if (value is! String) {
        _refuse(
          '$here/properties/$tagKey',
          'an arm pins the tag `$tagKey` with a `const` of text',
        );
      }
      if (tags.contains(value)) {
        _refuse('$here/properties/$tagKey', 'two arms are tagged `$value`');
      }
      tags.add(value);
      final armClass = base + _className(value, '$here/properties/$tagKey');
      _claim(armClass, here);
      armClasses.add(armClass);
      final fields = _fields(a, here, armClass, {tagKey});
      armTexts.add(
        _classText(armClass, _doc(a), fields, base: base, tag: (tagKey, value)),
      );
    }
    final b = StringBuffer()
      ..write(_docLines(_doc(s), ''))
      ..writeln('sealed class $base {')
      ..writeln('  const $base();')
      ..writeln()
      ..writeln(
        '  /// Reads [value], a node of a value: refused when its tag is not',
      )
      ..writeln(
        '  /// one of the arms or an arm\'s fields are not what the schema says.',
      )
      ..writeln('  factory $base.fromValue(guatiao.Ref value) =>')
      ..writeln('      $base.fromDart(value.toDart());')
      ..writeln()
      ..writeln('  /// Reads [plain], what `Ref.toDart()` answers, at [path].')
      ..writeln(
        "  factory $base.fromDart(Object? plain, [String path = r'\$']) {",
      )
      ..writeln('    final map = g.readMap(plain, path);')
      ..writeln(
        '    return switch (g.readTag(map, ${_lit(tagKey)}, path, '
        '[${tags.map(_lit).join(', ')}])) {',
      );
    for (var i = 0; i < tags.length; i++) {
      b.writeln(
        '      ${_lit(tags[i])} => ${armClasses[i]}.fromDart(plain, path),',
      );
    }
    b
      ..writeln("      _ => throw StateError('unreachable'),")
      ..writeln('    };')
      ..writeln('  }')
      ..writeln()
      ..writeln('  /// This as plain Dart: a map of what is written.')
      ..writeln('  Map<String, Object?> toDart();')
      ..writeln()
      ..writeln('  /// This as a value.')
      ..writeln(
        '  guatiao.Value toValue() => guatiao.Value.fromDart(toDart());',
      )
      ..writeln('}');
    _declarations[slot] = ['$b', ...armTexts].join('\n');
    return type;
  }
}
