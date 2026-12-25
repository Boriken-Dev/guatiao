// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// What `dart run guatiao:kind` writes: the Dart for a document of kinds,
/// and a package's library identity from its `pubspec.yaml`. Plain text
/// in, plain text out; nothing native.
library;

import 'dart:convert';

/// Why only Rust and C carry each kind of [kinds] that they alone do, by
/// name, in the core's words: a slot of it takes records, the caller's
/// records written in place as a `bytes_mut` is ("slot `pull` takes
/// records (`Unit`), which only Rust and C carry"), or a slot of it takes
/// or answers an object of such a kind ("`converter` opens a `run`: " then
/// the other's reason), whatever the path between the two. The library's
/// reader refuses records where none crosses.
Map<String, String> onlyRustAndC(List<Map<String, Object?>> kinds) {
  final why = <String, String>{};
  List<Map> slotsOf(Map<String, Object?> kind) =>
      (kind['slots'] as List? ?? const []).whereType<Map>().toList();
  for (final kind in kinds) {
    final name = kind['name'];
    if (name is! String) continue;
    for (final slot in slotsOf(kind)) {
      for (final arg in (slot['args'] as List? ?? const []).whereType<Map>()) {
        if (arg['type'] == 'records' && !why.containsKey(name)) {
          why[name] =
              'slot `${slot['name']}` takes records (`${arg['record']}`), '
              'which only Rust and C carry';
        }
      }
    }
  }
  for (var changed = true; changed;) {
    changed = false;
    for (final kind in kinds) {
      final name = kind['name'];
      if (name is! String || why.containsKey(name)) continue;
      final opened = [
        for (final slot in slotsOf(kind))
          for (final t in [
            ...(slot['args'] as List? ?? const []).whereType<Map>(),
            if (slot['answer'] is Map) slot['answer'] as Map,
          ])
            if (t['type'] == 'object' && t['kind'] is String)
              t['kind'] as String,
      ];
      for (final other in opened) {
        if (other != name && why.containsKey(other)) {
          why[name] = '`$name` opens a `$other`: ${why[other]}';
          changed = true;
          break;
        }
      }
    }
  }
  return why;
}

/// A kind's name as a Dart type name: `session_backend` is
/// `SessionBackend`.
String typeNameOf(String kindName) {
  final name = kindName
      .split(RegExp('[^A-Za-z0-9]+'))
      .where((part) => part.isNotEmpty)
      .map((part) => part[0].toUpperCase() + part.substring(1))
      .join();
  if (name.isEmpty) {
    throw FormatException('the kind "$kindName" has no letters to name a type');
  }
  return RegExp('^[0-9]').hasMatch(name) ? 'Kind$name' : name;
}

/// A slot's or argument's name in Dart: `greet_into` is `greetInto`.
String memberNameOf(String name) {
  final parts = name.split(RegExp('_+')).where((p) => p.isNotEmpty).toList();
  if (parts.isEmpty) return name;
  return parts.first +
      parts.skip(1).map((p) => p[0].toUpperCase() + p.substring(1)).join();
}

const Set<String> _keywords = {
  'abstract',
  'as',
  'assert',
  'async',
  'await',
  'base',
  'break',
  'case',
  'catch',
  'class',
  'const',
  'continue',
  'covariant',
  'default',
  'deferred',
  'do',
  'dynamic',
  'else',
  'enum',
  'export',
  'extends',
  'extension',
  'external',
  'factory',
  'false',
  'final',
  'finally',
  'for',
  'Function',
  'get',
  'hide',
  'if',
  'implements',
  'import',
  'in',
  'interface',
  'is',
  'late',
  'library',
  'mixin',
  'new',
  'null',
  'of',
  'on',
  'operator',
  'part',
  'required',
  'rethrow',
  'return',
  'sealed',
  'set',
  'show',
  'static',
  'super',
  'switch',
  'sync',
  'this',
  'throw',
  'true',
  'try',
  'type',
  'typedef',
  'var',
  'void',
  'when',
  'while',
  'with',
  'yield',
};

/// A kind's `generations`, the hash of each generation after the first,
/// checked against its slots' `since`: the generations follow one another,
/// from 1 with none left out, a later slot is optional, and there is one
/// hash for each generation after the first. Empty for a kind that never
/// grew. [FormatException] in the library's words otherwise.
List<int> generationsOf(Map<String, Object?> kind) {
  final name = kind['name'];
  final given = kind['generations'];
  if (given != null &&
      (given is! List ||
          given.any((h) => h is! int || h < 0 || h > 0xffffffff))) {
    throw FormatException('$name: generations is a list of 32-bit hashes');
  }
  final generations = [...?(given as List?)?.cast<int>()];
  var last = 0;
  for (final (i, s) in (kind['slots'] as List? ?? const []).indexed) {
    final slot = (s! as Map).cast<String, Object?>();
    final where = '$name.${slot['name']}';
    final given = slot['since'];
    if (given != null && (given is! int || given < 0)) {
      throw FormatException('$where: since is $given, not a generation');
    }
    final since = given as int? ?? 0;
    if (given == 0) {
      throw FormatException(
        '$where: since is 0: a slot the kind was born with says no `since`',
      );
    }
    if (i == 0 && since > 0) {
      throw FormatException(
        '$where: since is $since on the first slot: a kind is born with at '
        'least one slot, of generation 0',
      );
    }
    if (since < last) {
      throw FormatException(
        '$where is of generation $since, after a slot of generation $last: '
        "a generation's slots come after every earlier generation's",
      );
    }
    if (since > last + 1) {
      throw FormatException(
        '$where: since is $since, after generation $last: generations are '
        'numbered from 1 with none left out',
      );
    }
    if (since > 0 && slot['required'] == true) {
      throw FormatException(
        '$where is required and of generation $since: a slot added after a '
        'kind was born may be absent, so it is optional',
      );
    }
    last = since;
  }
  if (generations.length != last) {
    throw FormatException(
      last == 0
          ? '$name: no slot says `since`: a kind that never grew has no '
                '`generations`'
          : '$name: the slots reach generation $last, and the kind holds '
                '${generations.length} generation hashes: one for each '
                'generation after the first',
    );
  }
  return generations;
}

/// What a remote answers itself: a slot of one of these names is written
/// with a `_` after it.
const Set<String> reservedMemberNames = _reserved;

const Set<String> _reserved = {
  'kind',
  'table',
  'size',
  'ctx',
  'has',
  'generations',
  'slot',
  'destroy',
  'isDestroyed',
  'hashCode',
  'toString',
  'runtimeType',
  'noSuchMethod',
};

/// Each slot's method in Dart, in order: its name in lowerCamelCase. A
/// keyword or a name in [own], the class's own, gains a `_`, which no
/// slot's name in Dart ends with (`size` is `size_`); two slots one name in
/// Dart (`foo_bar` and `fooBar`) are refused. The slot's name in C does not
/// change.
List<String> _slotNames(
  List<Map<String, Object?>> slots,
  String kind,
  Set<String> own,
) {
  final plain = <String>[];
  for (final slot in slots) {
    final name = slot['name']! as String;
    final m = memberNameOf(name);
    if (plain.contains(m)) {
      throw FormatException('$kind.$name: $m is taken in Dart by another slot');
    }
    plain.add(m);
  }
  return [
    for (final p in plain)
      own.contains(p) || _keywords.contains(p) ? '${p}_' : p,
  ];
}

/// The generated code's own locals, which no argument may be called.
const Set<String> _locals = {
  'c',
  's',
  'out',
  'err',
  'status',
  'ctx',
  'target',
  'result',
  'slot',
  'fn',
  'gateEnter',
  'gateLeave',
};

/// Each argument's name in Dart: the description's in lowerCamelCase, or
/// `arg<i>` for one with none or none Dart can spell. A keyword or one of
/// the generated code's own names gains `_` until no other argument has
/// it; two arguments one name in Dart (`foo_bar` and `fooBar`) are refused.
List<String> _argNames(
  List<Object?> args,
  String where, {
  Set<String> also = const {},
}) {
  final plain = <String>[];
  for (final (i, a) in args.indexed) {
    final name = a is Map ? a['name'] : null;
    final camel = name is String ? memberNameOf(name) : 'arg$i';
    final spelled = RegExp(r'^[A-Za-z_$][A-Za-z0-9_$]*$').hasMatch(camel)
        ? camel
        : 'arg$i';
    final first = plain.indexOf(spelled);
    if (first >= 0) {
      throw FormatException(
        '$where: arguments $first and $i are both $spelled in Dart; name '
        'one otherwise',
      );
    }
    plain.add(spelled);
  }
  final names = <String>[];
  for (final p in plain) {
    var name = p;
    if (_keywords.contains(name) ||
        _locals.contains(name) ||
        also.contains(name)) {
      do {
        name = '${name}_';
      } while (plain.contains(name) || names.contains(name));
    }
    names.add(name);
  }
  return names;
}

const Map<String, (String, String)> _scalars = {
  'bool': ('Bool', 'bool'),
  'i8': ('Int8', 'int'),
  'i16': ('Int16', 'int'),
  'i32': ('Int32', 'int'),
  'i64': ('Int64', 'int'),
  'u8': ('Uint8', 'int'),
  'u16': ('Uint16', 'int'),
  'u32': ('Uint32', 'int'),
  'u64': ('Uint64', 'int'),
  'isize': ('IntPtr', 'int'),
  'usize': ('Size', 'int'),
  'f32': ('Float', 'double'),
  'f64': ('Double', 'double'),
};

/// Each C argument type's letter in a gate signature (`guatiao_gate.h`):
/// a C `bool` is one unsigned byte; a view (`guatiao_str`, `guatiao_bytes`,
/// `guatiao_bytes_mut`) a pointer and a `size_t`; a `guatiao_object` a
/// table, its size and a `ctx`.
const Map<String, String> _letters = {
  'Bool': 'a',
  'Int8': '1',
  'Int16': '2',
  'Int32': '4',
  'Int64': '8',
  'Uint8': 'a',
  'Uint16': 'c',
  'Uint32': 'e',
  'Uint64': 'g',
  'IntPtr': 'n',
  'Size': 'z',
  'Float': 'f',
  'Double': 'd',
  'guatiao_str': '{pz}',
  'guatiao_bytes': '{pz}',
  'guatiao_bytes_mut': '{pz}',
  'guatiao_object': '{pzp}',
};

/// [native], an argument's C type as the slot typedef spells it, as a gate
/// signature letter: any `Pointer<...>` is `p`.
String _letter(String native) =>
    native.startsWith('Pointer<') ? 'p' : _letters[native]!;

/// One argument: its C type twice (the native typedef and the Dart one),
/// the types each side sees, and how each side crosses it.
final class _Arg {
  _Arg({
    required this.name,
    required this.native,
    required this.dart,
    required this.caller,
    required this.callee,
    required this.toC,
    required this.fromC,
    this.taken = false,
  });

  final String name;
  final String native;
  final String dart;
  final String caller;
  final String callee;
  final String toC;
  final String fromC;
  final bool taken;
}

/// One answer: its out pointer's C type, the types each side sees, and how
/// each side reads or writes it.
final class _Answer {
  const _Answer({
    required this.pointee,
    required this.caller,
    required this.callee,
    required this.outSlot,
    required this.read,
    required this.write,
  });

  /// What the out pointer points at; empty for no answer.
  final String pointee;
  final String caller;
  final String callee;

  /// The caller's out slot, built in its scope.
  final String outSlot;

  /// The caller reads `out`.
  final String read;

  /// The callee writes `result` into `out`.
  final String write;
}

const _none = _Answer(
  pointee: '',
  caller: 'void',
  callee: 'void',
  outSlot: '',
  read: '',
  write: '',
);

final class _Generator {
  _Generator(this.document, this.kindImports);

  final Map<String, Object?> document;

  /// Object kinds another document describes, each with the library
  /// `dart run guatiao:kind` wrote for it.
  final Map<String, String> kindImports;
  final Map<String, String> names = {};
  final Set<String> imports = {};
  final Set<String> declared = {};

  List<Map<String, Object?>> get kinds => [
    for (final k in document['kinds']! as List)
      (k! as Map).cast<String, Object?>(),
  ];

  void claim(String name, String what) {
    if (!declared.add(name)) {
      throw FormatException('$what would declare $name twice');
    }
  }

  String kindRef(Map<String, Object?> type, String where) {
    final named = type['kind'];
    final found = named is String ? names[named] : null;
    if (found == null) {
      throw FormatException(
        '$where: the object kind $named is not in this document',
      );
    }
    return found;
  }

  _Arg arg(Map<String, Object?> type, String name, String where) {
    final t = type['type'];
    final scalar = _scalars[t];
    if (scalar != null) {
      return _Arg(
        name: name,
        native: scalar.$1,
        dart: scalar.$2,
        caller: scalar.$2,
        callee: scalar.$2,
        toC: name,
        fromC: name,
      );
    }
    final pass = type['pass'] ?? 'borrowed';
    switch (t) {
      case 'str':
        return _Arg(
          name: name,
          native: 'guatiao_str',
          dart: 'guatiao_str',
          caller: 'String',
          callee: 'String',
          toC: 'c.str($name)',
          fromC: 's.str($name)',
        );
      case 'bytes':
        imports.add('typed_data');
        return _Arg(
          name: name,
          native: 'guatiao_bytes',
          dart: 'guatiao_bytes',
          caller: 'List<int>',
          callee: 'Uint8List',
          toC: 'c.bytes($name)',
          fromC: 's.bytes($name)',
        );
      case 'records':
        // A `bytes_mut` of records: `onlyRustAndC` leaves its kind out.
        throw FormatException('$where: records cross from Rust and C only');
      case 'bytes_mut':
        imports.add('typed_data');
        return _Arg(
          name: name,
          native: 'guatiao_bytes_mut',
          dart: 'guatiao_bytes_mut',
          caller: 'Uint8List',
          callee: 'Uint8List',
          toC: 'c.bytesMut($name)',
          fromC: 's.bytesMut($name)',
        );
      case 'value' || 'map' || 'list':
        final c = 'guatiao_$t';
        final up = t == 'value'
            ? 'Value'
            : t == 'map'
            ? 'Map'
            : 'List';
        final view = t == 'value'
            ? 'Ref'
            : t == 'map'
            ? 'MapRef'
            : 'ListRef';
        switch (pass) {
          case 'taken':
            imports.addAll(['Value']);
            return _Arg(
              name: name,
              native: 'Pointer<$c>',
              dart: 'Pointer<$c>',
              caller: t == 'value' ? 'Object?' : 'Object',
              callee: 'Value',
              toC: 'c.take$up($name)',
              fromC: 's.taken$up($name)',
              taken: true,
            );
          case 'lent':
            imports.addAll(['Ref', view]);
            return _Arg(
              name: name,
              native: 'Pointer<$c>',
              dart: 'Pointer<$c>',
              caller: 'Ref',
              callee: view,
              toC: 'c.lend$up($name)',
              fromC: 's.lent$up($name)',
            );
          case 'borrowed' when t == 'value':
            final nullable = type['nullable'] == true;
            imports.add('Ref');
            return _Arg(
              name: name,
              native: 'Pointer<$c>',
              dart: 'Pointer<$c>',
              caller: 'Object?',
              callee: nullable ? 'Ref?' : 'Ref',
              toC: nullable
                  ? 'c.borrowValue($name, nullable: true)'
                  : 'c.borrowValue($name)',
              fromC: nullable
                  ? 's.borrowedValue($name, nullable: true)'
                  : 's.borrowedValue($name)!',
            );
          case 'borrowed' when t == 'map':
            imports.add('MapRef');
            return _Arg(
              name: name,
              native: 'Pointer<$c>',
              dart: 'Pointer<$c>',
              caller: 'Object',
              callee: 'MapRef',
              toC: 'c.borrowMap($name)',
              fromC: 's.borrowedMap($name)',
            );
          case 'borrowed' when t == 'list':
            imports.add('ListRef');
            return _Arg(
              name: name,
              native: 'Pointer<$c>',
              dart: 'Pointer<$c>',
              caller: 'Object',
              callee: 'ListRef',
              toC: 'c.borrowList($name)',
              fromC: 's.borrowedList($name)',
            );
        }
        throw FormatException('$where: a $t cannot be passed $pass');
      case 'object':
        final k = kindRef(type, where);
        if (pass == 'taken') {
          return _Arg(
            name: name,
            native: 'guatiao_object',
            dart: 'guatiao_object',
            caller: k,
            callee: '${k}Remote',
            toC: 'c.takeObject($k.kind, $name)',
            fromC: 's.takenObject($k.kind, $name)',
            taken: true,
          );
        }
        if (pass == 'lent') {
          return _Arg(
            name: name,
            native: 'Pointer<guatiao_object>',
            dart: 'Pointer<guatiao_object>',
            caller: k,
            callee: '${k}Remote',
            toC: 'c.lendObject($k.kind, $name)',
            fromC: 's.lentObject($k.kind, $name)',
          );
        }
        throw FormatException('$where: an object is passed taken or lent');
    }
    throw FormatException('$where: $t is not a type an argument can have');
  }

  /// A [sensitive] slot's text answer reaches the caller as a [Value] in
  /// the wiping allocator, and a tree is moved and kept there.
  _Answer answer(Object? given, String where, {bool sensitive = false}) {
    if (given == null) return _none;
    final type = (given as Map).cast<String, Object?>();
    final t = type['type'];
    final scalar = _scalars[t];
    if (scalar != null) {
      return _Answer(
        pointee: scalar.$1,
        caller: scalar.$2,
        callee: scalar.$2,
        outSlot: 'c.arena<${scalar.$1}>()',
        read: 'out.value',
        write: 'out.value = result;',
      );
    }
    switch (t) {
      case 'text' when sensitive:
        imports.add('Value');
        return const _Answer(
          pointee: 'guatiao_string',
          caller: 'Value',
          callee: 'Object',
          outSlot: 'c.textOut()',
          read: 'c.sensitiveTextAnswer(out)',
          write: 's.sensitiveTextAnswer(out, result);',
        );
      case 'text':
        return const _Answer(
          pointee: 'guatiao_string',
          caller: 'String',
          callee: 'String',
          outSlot: 'c.textOut()',
          read: 'c.textAnswer(out)',
          write: 's.textAnswer(out, result);',
        );
      case 'value' || 'map' || 'list':
        imports.add('Value');
        final up = t == 'value'
            ? 'Value'
            : t == 'map'
            ? 'Map'
            : 'List';
        final mark = sensitive ? 'sensitive: true' : '';
        return _Answer(
          pointee: 'guatiao_$t',
          caller: 'Value',
          callee: t == 'value' ? 'Object?' : 'Object',
          outSlot: 'c.${t}Out($mark)',
          read: 'c.${up.toLowerCase()}Answer(out${sensitive ? ', $mark' : ''})',
          write:
              's.${up.toLowerCase()}Answer(out, result${sensitive ? ', $mark' : ''});',
        );
      case 'object':
        final k = kindRef(type, where);
        return _Answer(
          pointee: 'guatiao_object',
          caller: '${k}Remote',
          callee: k,
          outSlot: 'c.objectOut()',
          read: 'c.objectAnswer($k.kind, out)',
          write: 's.objectAnswer($k.kind, out, result);',
        );
    }
    throw FormatException('$where: an answer cannot be $t');
  }

  String generate({String? source, String? command}) {
    if (document['kinds'] is! List) {
      throw const FormatException('a kinds document is {"kinds": [...]}');
    }
    final refused = onlyRustAndC(kinds);
    for (final kind in kinds) {
      final name = kind['name'];
      if (name is! String) throw const FormatException('a kind has a name');
      if (kindImports.containsKey(name) || refused.containsKey(name)) continue;
      final type = typeNameOf(name);
      if (names.containsValue(type)) {
        throw FormatException('two kinds are $type in Dart');
      }
      names[name] = type;
    }
    for (final MapEntry(key: kind) in kindImports.entries) {
      final type = typeNameOf(kind);
      if (names.containsValue(type)) {
        throw FormatException('two kinds are $type in Dart');
      }
      names[kind] = type;
    }
    final body = <String>[
      for (final kind in kinds)
        if (refused[kind['name']] case final why?)
          '// The kind ${kind['name']} is not written for Dart: $why.\n'
        else if (!kindImports.containsKey(kind['name']))
          ...declareKind(kind),
    ];
    final libraries = kindImports.values.toSet().toList()..sort();
    final text = body.join('\n');
    final structs = {
      for (final m in RegExp(r'\bguatiao_[a-z_]+\b').allMatches(text)) m[0]!,
    }.toList()..sort();
    final shown = imports.where((i) => i != 'typed_data').toList()..sort();
    final lines = [
      '// GENERATED by `dart run guatiao:kind`'
          '${source == null ? '' : ' from $source'}. DO NOT EDIT.',
      if (command != null) '// Regenerate: $command',
      '',
      '// The C structs and slot typedefs keep the header\'s spelling.',
      '// ignore_for_file: camel_case_types',
      '',
      "import 'dart:ffi';",
      if (imports.contains('typed_data')) "import 'dart:typed_data';",
      '',
      "import 'package:guatiao/ffi.dart'",
      '    show',
      for (final (i, s) in structs.indexed)
        '        $s${i == structs.length - 1 ? ';' : ','}',
      if (shown.isNotEmpty)
        "import 'package:guatiao/guatiao.dart' show ${shown.join(', ')};",
      "import 'package:guatiao/kind_glue.dart';",
      "import 'package:guatiao/kinds.dart';",
      if (libraries.isNotEmpty) '',
      for (final uri in libraries) "import '$uri';",
      '',
      ...body,
    ];
    return '${lines.join('\n').trimRight()}\n';
  }

  List<String> doc(
    Object? text, [
    String indent = '',
    List<String> extra = const [],
  ]) {
    final lines = [
      if (text is String && text.isNotEmpty) ...text.split('\n'),
      if (text is String && text.isNotEmpty && extra.isNotEmpty) '',
      ...extra,
    ];
    return [
      for (final line in lines)
        line.isEmpty ? '$indent///' : '$indent/// $line',
    ];
  }

  List<String> declareKind(Map<String, Object?> kind) {
    final kindName = kind['name']! as String;
    final n = names[kindName]!;
    final object = kind['object'] == true;
    final floorHash = kind['floor_hash'];
    if (floorHash is! int) throw FormatException('$kindName: a floor_hash');
    final slots = [
      for (final s in kind['slots']! as List)
        (s! as Map).cast<String, Object?>(),
    ];
    final generations = generationsOf(kind);
    claim(n, kindName);
    claim('${n}Remote', kindName);
    claim('${n}Kind', kindName);
    final methods = _slotNames(slots, kindName, _reserved);
    final required = <String>[];
    final optionalSlots = <String>[];
    final remote = <String>[];
    final kindCase = <String>[];
    final typeCase = <String>[];
    final shimCase = <String>[];
    final shims = <String>[];
    final signatures = <String>[];
    final typedefs = <String>[];
    final slotSpecs = <String>[];
    for (var i = 0; i < slots.length; i++) {
      final slot = slots[i];
      final slotName = slot['name']! as String;
      final where = '$kindName.$slotName';
      final m = methods[i];
      final typeName = memberNameOf(slotName);
      final isRequired = slot['required'] == true;
      final fallible = slot['fallible'] == true;
      final described = slot['args'] as List? ?? const [];
      final argNames = _argNames(described, where);
      final args = [
        for (final (j, a) in described.indexed)
          arg(
            (a! as Map).cast<String, Object?>(),
            argNames[j],
            '$where argument $j',
          ),
      ];
      final sensitive = slot['sensitive'] == true;
      final ans = answer(slot['answer'], '$where answer', sensitive: sensitive);
      final pascal = '${typeName[0].toUpperCase()}${typeName.substring(1)}';
      final iface = isRequired ? n : '$n$pascal';
      final c = '_$n$pascal';
      final cParams = [
        'Pointer<Void> ctx',
        for (final a in args) '${a.dart} ${a.name}',
        if (ans.pointee.isNotEmpty) 'Pointer<${ans.pointee}> out',
        if (fallible) 'Pointer<guatiao_provider_error> err',
      ];
      final nativeTypes = [
        'Pointer<Void>',
        for (final a in args) a.native,
        if (ans.pointee.isNotEmpty) 'Pointer<${ans.pointee}>',
        if (fallible) 'Pointer<guatiao_provider_error>',
      ];
      final dartTypes = [
        'Pointer<Void>',
        for (final a in args) a.dart,
        if (ans.pointee.isNotEmpty) 'Pointer<${ans.pointee}>',
        if (fallible) 'Pointer<guatiao_provider_error>',
      ];
      signatures.add("    $i => 'u(${nativeTypes.map(_letter).join()})',");
      typedefs
        ..add('typedef ${c}C = Uint32 Function(${nativeTypes.join(', ')});')
        ..add('typedef ${c}D = int Function(${dartTypes.join(', ')});');
      final since = slot['since'] as int? ?? 0;
      slotSpecs.add(
        "KindSlot('$slotName'${isRequired ? ', required: true' : ''}"
        "${fallible ? ', fallible: true' : ''}"
        "${sensitive ? ', sensitive: true' : ''}"
        "${since > 0 ? ', since: $since' : ''})",
      );

      // The method a provider implements.
      final calleeSig =
          '${ans.callee} $m(${args.map((a) => '${a.callee} ${a.name}').join(', ')});';
      if (isRequired) {
        required
          ..addAll(doc(slot['doc'], '  '))
          ..add('  $calleeSig');
      } else {
        claim(iface, where);
        optionalSlots
          ..addAll(
            doc(slot['doc'], '', [
              '`$slotName` of the `$kindName` kind: an optional slot, which a provider may leave null.',
            ]),
          )
          ..add('abstract interface class $iface {')
          ..add('  $calleeSig')
          ..add('}')
          ..add('');
      }

      // The caller's method: arguments built, handed-over ones last.
      final ordered = [
        ...args.where((a) => !a.taken),
        ...args.where((a) => a.taken),
      ];
      remote
        ..addAll(
          doc(slot['doc'], '  ', [
            if (!isRequired && (slot['since'] as int? ?? 0) > 0)
              'Throws `Unsupported` when the provider left it null or its table was built before generation ${slot['since']}: `has(\'$slotName\')` asks first.'
            else if (!isRequired)
              'Throws `Unsupported` when the provider left it null: `has(\'$slotName\')` asks first.',
          ]),
        )
        ..add('  @override')
        ..add(
          '  ${ans.caller} $m(${args.map((a) => '${a.caller} ${a.name}').join(', ')}) {',
        )
        ..add('    final c = CallScope(${sensitive ? 'sensitive: true' : ''});')
        ..add('    try {')
        ..addAll([
          for (final a in ordered) '      final ${a.name}\$ = ${a.toC};',
        ])
        ..addAll([
          if (ans.pointee.isNotEmpty) '      final out = ${ans.outSlot};',
        ])
        ..addAll([if (fallible) '      final err = c.errorOut();'])
        ..add('      final fn = slot($i)')
        ..add('          .cast<NativeFunction<${c}C>>()')
        ..add('          .asFunction<${c}D>();')
        ..add('      gateEnter();')
        ..add('      final status = fn(')
        ..add(
          '        ${['ctx', for (final a in args) '${a.name}\$', if (ans.pointee.isNotEmpty) 'out', if (fallible) 'err'].join(', ')},',
        )
        ..add('      );')
        ..add('      gateLeave();')
        ..add(
          "      c.check(status, ${fallible ? 'err' : 'null'}, '$slotName');",
        )
        ..addAll([if (ans.pointee.isNotEmpty) '      return ${ans.read};'])
        ..add('    } finally {')
        ..add('      c.close();')
        ..add('    }')
        ..add('  }')
        ..add('');

      kindCase.add('    $i => target is $iface,');
      typeCase.add('    $i => <T>[] is List<$iface>,');
      shimCase.add('    $i => _serve$c.cast(),');

      // The shim a C caller reaches: handed-over arguments taken first, so
      // a refusal still frees them.
      final taken = args.where((a) => a.taken);
      final others = args.where((a) => !a.taken);
      final call = 'target.$m(${args.map((a) => '${a.name}\$').join(', ')})';
      shims
        ..add(
          'final Pointer<NativeFunction<${c}C>> _serve$c = Pointer.fromFunction<${c}C>(',
        )
        ..add('  _serve${c}Body,')
        ..add('  100,')
        ..add(');')
        ..add('')
        ..add('int _serve${c}Body(${cParams.join(', ')}) {')
        ..add(
          "  final s = ServeScope('$where', ${fallible ? 'err' : 'null'}"
          "${sensitive ? ', sensitive: true' : ''});",
        )
        ..add('  try {')
        ..addAll([for (final a in taken) '    final ${a.name}\$ = ${a.fromC};'])
        ..add('    final target = s.held<$iface>(ctx);')
        ..addAll([
          for (final a in others) '    final ${a.name}\$ = ${a.fromC};',
        ])
        ..add('    s.running();')
        ..addAll(
          ans.pointee.isEmpty
              ? ['    $call;']
              : ['    final result = $call;', '    ${ans.write}'],
        )
        ..add('  } on Object catch (e) {')
        ..add('    s.fail(e);')
        ..add('  }')
        ..add('  return s.close();')
        ..add('}')
        ..add('');
    }
    final optional = [
      for (final s in slots)
        if (s['required'] != true)
          '$n${memberNameOf(s['name']! as String)[0].toUpperCase()}${memberNameOf(s['name']! as String).substring(1)}',
    ];
    return [
      ...doc(kind['doc'], '', [
        'The `$kindName` kind: what ${object ? 'an object of it' : 'a provider of it'} '
            'implements${optional.isEmpty ? '.' : ', and each optional slot an interface of its own (${optional.map((o) => '[$o]').join(', ')}).'}',
      ]),
      'abstract interface class $n {',
      '  /// The kind: what a provider lists and a host binds with.',
      '  static final ${n}Kind kind = ${n}Kind._();',
      if (required.isNotEmpty) '',
      ...required,
      '}',
      '',
      ...optionalSlots,
      '/// A caller\'s handle on a `$kindName` ${object ? 'object' : 'table'}: a method per slot.',
      'final class ${n}Remote extends KindRemote',
      '    implements ${[n, ...optional].join(', ')} {',
      '  ${n}Remote._(',
      '    ${n}Kind super.kind,',
      '    super.table,',
      '    super.size,',
      '    super.ctx, {',
      '    super.scope,',
      '    super.owned,',
      '  });',
      '',
      ...remote,
      '}',
      '',
      '/// The `$kindName` kind as data: its slots, and the glue that calls and serves them.',
      'final class ${n}Kind extends Kind<${n}Remote> {',
      '  ${n}Kind._()',
      '    : super(',
      "        name: '$kindName',",
      '        floorHash: $floorHash,',
      '        isObject: $object,',
      '        slots: const [',
      ...[for (final s in slotSpecs) '          $s,'],
      '        ],',
      if (generations.isNotEmpty)
        '        generations: const [${generations.join(', ')}],',
      '      );',
      '',
      '  @override',
      '  ${n}Remote remote(',
      '    Pointer<Void> table,',
      '    int size,',
      '    Pointer<Void> ctx, {',
      '    SlotCall? scope,',
      '    bool owned = false,',
      '  }) => ${n}Remote._(this, table, size, ctx, scope: scope, owned: owned);',
      '',
      '  @override',
      '  bool slotServedBy(Object target, int index) => switch (index) {',
      ...kindCase,
      '    _ => false,',
      '  };',
      '',
      '  @override',
      '  bool slotServedByType<T>(int index) => switch (index) {',
      ...typeCase,
      '    _ => false,',
      '  };',
      '',
      '  @override',
      '  Pointer<Void> shim(int index) => switch (index) {',
      ...shimCase,
      '    _ => throw RangeError.index(index, slots),',
      '  };',
      '',
      '  @override',
      '  String signature(int index) => switch (index) {',
      ...signatures,
      '    _ => throw RangeError.index(index, slots),',
      '  };',
      '}',
      '',
      ...typedefs,
      '',
      ...shims,
    ];
  }
}

/// The Dart for [document], a decoded kinds description: per kind an
/// abstract interface class of its required slots with the kind as its
/// static `kind`, one per optional slot, a `<Kind>Remote` a caller holds,
/// and the `<Kind>Kind` that calls and serves a table. [FormatException]
/// for a document it cannot write. A kind only Rust and C carry
/// ([onlyRustAndC]) is left out, a comment saying why in its place.
///
/// [imports] names an object kind a slot takes or answers that another
/// document describes, with the library `dart run guatiao:kind` wrote for
/// that document (`{'listener': 'listener_kind.dart'}`): it is imported,
/// not written again, even when [document] embeds a copy of it.
String generateKinds(
  Map<String, Object?> document, {
  String? source,
  String? command,
  Map<String, String> imports = const {},
}) => _Generator(document, imports).generate(source: source, command: command);

/// Names a remote client's own members take, so no slot may be called one.
const Set<String> _clientReserved = {
  'callee',
  'has',
  'generations',
  'invoke',
  'object',
  'alive',
  'release',
  'hashCode',
  'toString',
  'runtimeType',
  'noSuchMethod',
};

/// The generated remote code's own names, which no argument may be called.
const Set<String> _clientLocals = {'invoke', 'result', 'callee'};

final class _RemoteGenerator {
  _RemoteGenerator(this.document, this.kindImports);

  final Map<String, Object?> document;

  /// Object kinds another document describes, with the library written
  /// for that document's clients.
  final Map<String, String> kindImports;
  final Map<String, String> names = {};
  final Set<String> declared = {};
  final Set<String> shown = {};
  var typedData = false;

  List<Map<String, Object?>> get kinds => [
    for (final k in document['kinds']! as List)
      (k! as Map).cast<String, Object?>(),
  ];

  void claim(String name, String what) {
    if (!declared.add(name)) {
      throw FormatException('$what would declare $name twice');
    }
  }

  String kindRef(Map<String, Object?> type, String where) {
    final named = type['kind'];
    final found = named is String ? names[named] : null;
    if (found == null) {
      throw FormatException(
        '$where: the object kind $named is not in this document',
      );
    }
    return '${found}Client';
  }

  /// The type a caller passes for [type].
  String argType(Map<String, Object?> type, String where) {
    final t = type['type'];
    final scalar = _scalars[t];
    if (scalar != null) return scalar.$2;
    final pass = type['pass'] ?? 'borrowed';
    switch (t) {
      case 'str':
        return 'String';
      case 'bytes':
        return 'List<int>';
      case 'records':
        // A `bytes_mut` of records: `onlyRustAndC` leaves its kind out.
        throw FormatException('$where: records cross from Rust and C only');
      case 'bytes_mut':
        typedData = true;
        return 'Uint8List';
      case 'value':
        return 'Object?';
      case 'map':
        return 'Map<String, Object?>';
      case 'list':
        return 'List<Object?>';
      case 'object':
        kindRef(type, where);
        if (pass == 'taken' || pass == 'lent') {
          return 'Object';
        }
        throw FormatException('$where: an object is passed taken or lent');
    }
    throw FormatException('$where: $t is not a type an argument can have');
  }

  /// The type an answer comes as, and the expression making it from the
  /// wire's `result`.
  (String, String) answerOf(Object? given, String where) {
    if (given == null) return ('void', '');
    final type = (given as Map).cast<String, Object?>();
    final t = type['type'];
    switch (t) {
      case 'bool':
        return ('bool', 'result as bool');
      case 'f32' || 'f64':
        return ('double', '(result as num).toDouble()');
      case 'i64' || 'u64' || 'isize' || 'usize':
        return ('int', 'KindClient.int64(result)');
      case 'text':
        return ('String', 'result as String');
      case 'value':
        return ('Object?', 'result');
      case 'map':
        return ('Map<String, Object?>', 'result as Map<String, Object?>');
      case 'list':
        return ('List<Object?>', 'result as List<Object?>');
      case 'object':
        final k = kindRef(type, where);
        return (k, '$k(KindClient.object(result))');
    }
    if (_scalars.containsKey(t)) return ('int', 'result as int');
    throw FormatException('$where: an answer cannot be $t');
  }

  String generate({String? source, String? command}) {
    if (document['kinds'] is! List) {
      throw const FormatException('a kinds document is {"kinds": [...]}');
    }
    final refused = onlyRustAndC(kinds);
    for (final kind in kinds) {
      final name = kind['name'];
      if (name is! String) throw const FormatException('a kind has a name');
      if (kindImports.containsKey(name) || refused.containsKey(name)) continue;
      final type = typeNameOf(name);
      if (names.containsValue(type)) {
        throw FormatException('two kinds are $type in Dart');
      }
      names[name] = type;
    }
    for (final MapEntry(key: kind) in kindImports.entries) {
      final type = typeNameOf(kind);
      if (names.containsValue(type)) {
        throw FormatException('two kinds are $type in Dart');
      }
      names[kind] = type;
    }
    final body = <String>[
      for (final kind in kinds)
        if (refused[kind['name']] case final why?)
          '// The kind ${kind['name']} is not written for Dart: $why.\n'
        else if (!kindImports.containsKey(kind['name']))
          ...declareKind(kind),
    ];
    final libraries = kindImports.values.toSet().toList()..sort();
    final shows = shown.toList()..sort();
    final lines = [
      '// GENERATED by `dart run guatiao:kind`'
          '${source == null ? '' : ' from $source'}. DO NOT EDIT.',
      if (command != null) '// Regenerate: $command',
      '',
      if (typedData) "import 'dart:typed_data';",
      if (typedData) '',
      "import 'package:guatiao/remote.dart' show ${shows.join(', ')};",
      if (libraries.isNotEmpty) '',
      for (final uri in libraries) "import '$uri';",
      '',
      ...body,
    ];
    return '${lines.join('\n').trimRight()}\n';
  }

  List<String> declareKind(Map<String, Object?> kind) {
    final kindName = kind['name']! as String;
    final n = names[kindName]!;
    final object = kind['object'] == true;
    final c = '${n}Client';
    claim(c, kindName);
    shown.addAll([
      'KindClient',
      if (object) ...[
        'ObjectClient',
        'RemoteObject',
      ] else ...[
        'RemoteCallee',
        'RemoteProvider',
      ],
    ]);
    final base = object ? 'ObjectClient' : 'KindClient';
    final slots = [
      for (final s in kind['slots']! as List)
        (s! as Map).cast<String, Object?>(),
    ];
    generationsOf(kind);
    final methods = _slotNames(slots, kindName, _clientReserved);
    final out = <String>[];
    for (final (i, slot) in slots.indexed) {
      final slotName = slot['name']! as String;
      final where = '$kindName.$slotName';
      final m = methods[i];
      final isRequired = slot['required'] == true;
      final described = slot['args'] as List? ?? const [];
      final argNames = _argNames(described, where, also: _clientLocals);
      final params = <String>[];
      for (final (j, a) in described.indexed) {
        final type = argType(
          (a! as Map).cast<String, Object?>(),
          '$where argument $j',
        );
        params.add('$type ${argNames[j]}');
      }
      final (type, convert) = answerOf(slot['answer'], '$where answer');
      final call = "invoke('$slotName', [${argNames.join(', ')}])";
      out
        ..addAll(
          _doc(slot['doc'], '  ', [
            if (!isRequired)
              'Throws `Unsupported` when the far side leaves it unfilled: `has(\'$slotName\')` asks first.',
          ]),
        )
        ..add('  Future<$type> $m(${params.join(', ')}) async {');
      if (type == 'void') {
        out.add('    await $call;');
      } else {
        out
          ..add('    final result = await $call;')
          ..add('    return $convert;');
      }
      out
        ..add('  }')
        ..add('');
    }
    if (out.isNotEmpty) out.removeLast();
    return [
      ..._doc(kind['doc'], '', [
        'The `$kindName` kind over a link: a method per slot, each a `Future`.',
      ]),
      'final class $c extends $base {',
      if (object) ...[
        '  /// A client over an object of the peer\'s.',
        "  $c(RemoteObject object) : super(object, '$kindName');",
      ] else ...[
        '  /// A client over a provider\'s `$kindName` table.',
        "  $c(RemoteCallee table) : super(table, '$kindName');",
        '',
        '  /// A client over [provider]\'s `$kindName` table; `null` when it has none.',
        '  static $c? of(RemoteProvider provider) {',
        "    final table = provider.table('$kindName');",
        '    return table == null ? null : $c(table);',
        '  }',
      ],
      if (out.isNotEmpty) '',
      ...out,
      '}',
      '',
    ];
  }
}

List<String> _doc(
  Object? text, [
  String indent = '',
  List<String> extra = const [],
]) {
  final lines = [
    if (text is String && text.isNotEmpty) ...text.split('\n'),
    if (text is String && text.isNotEmpty && extra.isNotEmpty) '',
    ...extra,
  ];
  return [
    for (final line in lines) line.isEmpty ? '$indent///' : '$indent/// $line',
  ];
}

/// The Dart a program with no `dart:ffi` calls the kinds of [document]
/// through a link: per kind a `<Kind>Client` with a method per slot
/// returning a `Future`, built on `package:guatiao/remote.dart`. Same
/// document and [imports] as [generateKinds], where each import is the
/// library written for that document's clients. [FormatException] for a
/// document it cannot write. A kind only Rust and C carry is left out, as
/// [generateKinds] leaves it.
String generateRemoteKinds(
  Map<String, Object?> document, {
  String? source,
  String? command,
  Map<String, String> imports = const {},
}) => _RemoteGenerator(
  document,
  imports,
).generate(source: source, command: command);

/// The top-level scalars of a `pubspec.yaml` this needs: `name`,
/// `version`, `description` (folded or literal blocks too), and the URLs.
Map<String, String> _pubspec(String yaml) {
  final out = <String, String>{};
  final lines = const LineSplitter().convert(yaml);
  for (var i = 0; i < lines.length; i++) {
    final m = RegExp(r'^([A-Za-z_]+):\s*(.*)$').firstMatch(lines[i]);
    if (m == null) continue;
    var value = m.group(2)!.trim();
    if (value.startsWith('#')) value = '';
    if (value.isEmpty || RegExp(r'^[>|][-+]?$').hasMatch(value)) {
      final literal = value.startsWith('|');
      final block = <String>[];
      while (i + 1 < lines.length &&
          (lines[i + 1].startsWith(' ') || lines[i + 1].trim().isEmpty)) {
        block.add(lines[++i].trim());
      }
      value = literal ? block.join('\n').trim() : block.join(' ').trim();
      if (!literal) value = value.replaceAll(RegExp(' +'), ' ');
    } else if (value.length >= 2 &&
        (value.startsWith("'") && value.endsWith("'") ||
            value.startsWith('"') && value.endsWith('"'))) {
      value = value.substring(1, value.length - 1);
    } else {
      value = value.replaceFirst(RegExp(r'\s+#.*$'), '');
    }
    if (value.isNotEmpty) out[m.group(1)!] = value;
  }
  return out;
}

String _quoted(String text) =>
    "'${text.replaceAll(r'\', r'\\').replaceAll("'", r"\'").replaceAll(r'$', r'\$').replaceAll('\n', r'\n')}'";

/// The Dart for a package's library identity, from its `pubspec.yaml`:
/// a `const LibraryIdentity` named [constant], its id the package's
/// `name`, its version its `version`, its meta the `description` (as
/// `summary`) and the package's URLs.
String generateIdentity(
  String pubspecYaml, {
  String constant = 'packageLibrary',
  String? source,
  String? command,
}) {
  final pubspec = _pubspec(pubspecYaml);
  final name = pubspec['name'];
  final version = pubspec['version'];
  if (name == null) throw const FormatException('the pubspec names no package');
  if (version == null) {
    throw const FormatException(
      "the pubspec's version is the library's version, and it has none",
    );
  }
  final urls = <String, String>{
    if (pubspec['homepage'] != null) 'Homepage': pubspec['homepage']!,
    if (pubspec['repository'] != null) 'Repository': pubspec['repository']!,
    if (pubspec['issue_tracker'] != null) 'Issues': pubspec['issue_tracker']!,
    if (pubspec['documentation'] != null)
      'Documentation': pubspec['documentation']!,
  };
  final meta = <String>[
    if (pubspec['description'] != null)
      "    'summary': ${_quoted(pubspec['description']!)},",
    if (urls.isNotEmpty) "    'urls': <String, Object?>{",
    for (final e in urls.entries)
      '      ${_quoted(e.key)}: ${_quoted(e.value)},',
    if (urls.isNotEmpty) '    },',
  ];
  return [
    '// GENERATED by `dart run guatiao:kind identity`'
        '${source == null ? '' : ' from $source'}. DO NOT EDIT.',
    if (command != null) '// Regenerate: $command',
    '',
    "import 'package:guatiao/kinds.dart';",
    '',
    '/// This package as a guatiao library: the id and version its',
    '/// `pubspec.yaml` names, and what it says about itself.',
    'const LibraryIdentity $constant = LibraryIdentity(',
    '  ${_quoted(name)},',
    '  ${_quoted(version)},',
    if (meta.isNotEmpty) ...['  meta: <String, Object?>{', ...meta, '  },'],
    ');',
    '',
  ].join('\n');
}
