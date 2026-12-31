// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show TextEditingController;
import 'package:guatiao/guatiao.dart' as guatiao;
import 'package:guatiao_intake/guatiao_intake.dart' as intake;

import 'field_schema.dart';
import 'judgement.dart';
import 'paths.dart';
import 'paths.dart' as paths;
import 'refs.dart';
import 'schema_at.dart';
import 'standing.dart';
import 'words.dart';

part 'open_value.dart';
part 'standing_tree.dart';

/// The hints a form gives one field: guatiao_intake's `widget`,
/// `placeholder`, `unit` and, for a field with members, its own `form`.
class FieldHints {
  const FieldHints(this.node);

  final Map<String, Object?> node;

  String? get widget => node['widget'] as String?;

  /// Whether the widget is one that masks what is typed, which makes the
  /// field a secret whatever the schema says.
  bool get masks => _masks(widget);

  static bool _masks(Object? widget) =>
      widget == 'password' || widget == 'new_password';

  String? get placeholder => node['placeholder'] as String?;
  String? get unit => node['unit'] as String?;

  /// The form of the field's own members, when it has one.
  Map<String, Object?> get form =>
      (node['form'] as Map?)?.cast<String, Object?>() ?? const {};
}

/// A section as the form lays it out.
class FormGroup {
  const FormGroup({
    required this.id,
    required this.title,
    required this.help,
    required this.fields,
  });

  /// The section's id; `''` for the default section.
  final String id;
  final String title;
  final String help;

  /// The member keys in it, in display order.
  final List<String> fields;
}

/// Answers the part shown for the field [field] describes, or `null` for
/// an ordinary field, drawn by its own schema, and for one whose part is not
/// chosen: what it holds is then no part's, and goes to none chosen after.
/// For a part chosen that is not known yet, answer [FormPartPending].
///
/// It is asked for each field when the model opens, after every change to
/// the record, and at [FormModel.partsChanged]; for a hidden field too, so
/// that what it holds leaves with its part, but not for what is inside one.
typedef PartFor = FormPart? Function(FormFieldSlot field);

/// A part of a form whose schema depends on another field: whose it is
/// ([id]), and whether its schema is known.
sealed class FormPart {
  const FormPart(this.id, {this.beside = false});

  /// Whose part it is, such as the provider chosen: what the field holds
  /// belongs to it, and never passes to another.
  final String id;

  /// Whether its members stand next to the field, in the object that holds
  /// it, rather than being the field's own value. A part not ready says so
  /// too: what stands there is known to be its own by nothing else.
  final bool beside;
}

/// A part whose schema is known: its fields are drawn from [schema] and
/// [form], laid over the one guatiao_intake's `forSchema` of [schema] makes.
final class FormPartReady extends FormPart {
  FormPartReady(
    super.id, {
    required this.schema,
    this.form,
    super.beside,
    Iterable<String> held = const [],
  }) : held = List.unmodifiable(held);

  final Map<String, Object?> schema;
  final Map<String, Object?>? form;

  /// Paths, within the part, of values that exist for this [id] and may not
  /// be shown, as `FormModel(held:)` names them for the record. An id for
  /// which nothing is stored names none: the placeholder written there would
  /// stand for what another id holds.
  final List<String> held;
}

/// A part being asked for: the field says so and takes no input, what it
/// holds stays in the value as it is, and `check()` reports it, so a form is
/// not saved over what nobody has seen.
final class FormPartPending extends FormPart {
  const FormPartPending(super.id, {super.beside});
}

/// A part that cannot be had, such as one no host reports: the field says
/// [why] and takes no input, and what it holds is written back untouched,
/// `check()` letting it pass.
final class FormPartUnknown extends FormPart {
  const FormPartUnknown(super.id, this.why, {super.beside});

  final String why;
}

/// A number kept as its exact text, written with `Value.number`.
class _NumberText {
  const _NumberText(this.text);
  final String text;
}

/// A text that does not read as its field's kind.
class _Untaken {
  const _Untaken(this.issue);
  final Worded issue;
}

/// What a person is filling in: a schema, the form it is shown with, and
/// the value that comes of it, held as a `guatiao.Value` so numbers keep
/// their text and bytes stay bytes.
///
/// Layout and visibility are guatiao_intake's (`layout`, `isVisible`).
/// Text that does not read as its field's kind (`12a` for an integer) is
/// kept as typed, left out of the value, and named in [issues].
///
/// It holds native or module memory: [close] it, or [dispose] it.
class FormModel extends ChangeNotifier {
  /// A model over [schema], shown with [form] laid over the form
  /// guatiao_intake's `forSchema` implies (that one alone when [form] is
  /// `null`), holding [value]: a plain Dart map or a `guatiao.Ref` onto
  /// one, copied either way.
  ///
  /// Its issues, and what the view draws, are in [words].
  ///
  /// [held] names paths whose values exist (a host keeps them) and may not
  /// be shown: each shows as set, is not checked, takes a new value, and
  /// can be cleared with an undo ([clearSecret], [keepSecret]). What
  /// [value] holds at a held path is taken out. [this.value] and
  /// [shownValue] write their `placeholder` at a held path left untouched.
  ///
  /// [partFor] answers, for a field whose schema depends on another field,
  /// the part drawn there ([FormPart]). A model with one keeps its whole
  /// value in the wiping allocator, since a secret may come with a part.
  ///
  /// Throws [StateError] when the form does not fit the schema, or a
  /// part's form its part's schema, [ArgumentError] when [value] is not a
  /// map or [schema] is a map, a variant or a list as a whole, not a
  /// record of fields, and [FormatException] for a held path off
  /// guatiao_intake's grammar.
  FormModel({
    required Map<String, Object?> schema,
    Map<String, Object?>? form,
    Object? value,
    FormWords words = const FormWords(),
    Iterable<String> held = const [],
    PartFor? partFor,
  }) : _spoken = words,
       _partFor = partFor,
       _scope = _Scope.of(schema, form) {
    try {
      final problem = intake.check(_scope.schema, _scope.form);
      if (problem != null) {
        throw StateError(
          'The form does not fit its schema: ${problem['message']}',
        );
      }
      _checkRecord(FieldSchema(_scope.schemaJson));
      final heldPaths = held.toList();
      for (final path in heldPaths) {
        parsePath(path);
      }
      // A schema with a secret in it keeps the whole value in the wiping
      // allocator, so what is freed is overwritten first.
      final initial = value ?? const <String, Object?>{};
      tree =
          _hasSecret(schema) ||
              _hasPasswordWidget(form) ||
              heldPaths.isNotEmpty ||
              partFor != null ||
              (value is guatiao.Ref && value.isSensitive)
          ? guatiao.Value.sensitive(initial)
          : value is guatiao.Ref
          ? value.clone()
          : guatiao.Value.fromDart(initial);
      if (tree.tag != guatiao.Tag.map) {
        tree.close();
        throw ArgumentError.value(value, 'value', 'not a map');
      }
      heldPaths.forEach(_takeHeld);
    } catch (_) {
      _scope.close();
      _closed = true;
      rethrow;
    }
    try {
      _askParts();
      _beginning = _standing();
    } catch (_) {
      close();
      rethrow;
    }
  }

  /// A model for a provider's configuration: [schema] is its config
  /// schema, [meta] its `meta` (either plain Dart, as a
  /// `Registry.catalog()` entry holds them, or a `guatiao.Ref`), shown
  /// with the form guatiao_intake's `providerForm` answers.
  factory FormModel.forProvider({
    required Object schema,
    Object? meta,
    Object? value,
    FormWords words = const FormWords(),
    Iterable<String> held = const [],
    PartFor? partFor,
  }) {
    final schemaJson = _plainMap(schema, 'schema');
    final found = intake.providerForm(inlineRefs(schemaJson), meta);
    Map<String, Object?> form = const {};
    if (found != null) {
      try {
        form = _plainMap(found, 'form');
      } finally {
        found.close();
      }
    }
    return FormModel(
      schema: schemaJson,
      form: form,
      value: value,
      words: words,
      held: held,
      partFor: partFor,
    );
  }

  /// Refuses a root that only a field's control draws: it would be an empty
  /// page.
  static void _checkRecord(FieldSchema root) {
    final entries = root.node['additionalProperties'];
    final open = root.isObject && (entries == true || entries is Map);
    if (root.isList && !root.isObject ||
        !root.node.containsKey('properties') &&
            (root.variantTag != null || open)) {
      throw ArgumentError(
        'the schema is a map, a variant or a list as a whole, and a form '
            'draws the fields of a record: put it in a field of an object\'s '
            'properties',
        'schema',
      );
    }
  }

  /// Whether any field the schema describes is `x-sensitive` or
  /// `writeOnly`.
  static bool _hasSecret(Object? node) {
    if (node is Map) {
      if (node['x-sensitive'] == true || node['writeOnly'] == true) return true;
      return node.values.any(_hasSecret);
    }
    if (node is List) return node.any(_hasSecret);
    return false;
  }

  /// Whether the form shows any field as a password ([FieldHints.masks]),
  /// which makes it a secret whatever the schema says.
  static bool _hasPasswordWidget(Object? node) {
    if (node is Map) {
      if (FieldHints._masks(node['widget'])) return true;
      return node.values.any(_hasPasswordWidget);
    }
    if (node is List) return node.any(_hasPasswordWidget);
    return false;
  }

  static Map<String, Object?> _plainMap(Object source, String name) {
    final dart = source is guatiao.Ref ? source.toDart() : source;
    if (dart is! Map) throw ArgumentError.value(source, name, 'not a map');
    return dart.cast<String, Object?>();
  }

  /// The schema of the whole record, its local `$ref`s followed.
  late final FieldSchema schema = FieldSchema(_scope.schemaJson);

  /// The words of what the model answers itself, and of a view given none
  /// of its own. Others given here are drawn at once, over what is typed,
  /// folded, focused and held; a reason the app gave ([refuse]) stays as it
  /// gave it.
  FormWords get words => _spoken;
  set words(FormWords words) {
    if (identical(words, _spoken)) return;
    _spoken = words;
    _changed();
  }

  FormWords _spoken;

  /// The path of the entry last added, for [addedBy].
  String? _added;

  /// The last refusal [addTextToList] or [addToMap] answered.
  Worded? _answered;

  final _Scope _scope;

  /// The scope of each group asked for: the schema it was made of, the one
  /// it was last asked with, and whether an arm on the way can change it.
  final _scopes =
      <String, ({Object? of, Object? asked, bool varies, _Scope scope})>{};

  /// The value being filled in. Read it freely; change it through this
  /// model, so the view hears of it.
  late final guatiao.Value tree;

  /// The form in use, as plain Dart.
  Map<String, Object?> get form => _scope.formJson;

  final _drafts = <String, String>{};
  final _issues = <String, Worded>{};
  final _ids = <String, List<int>>{};
  final _oneOrManySchemas = <String, _OneOrManySchemas>{};
  final _fieldSchemas = <String, _HeldSchema>{};

  /// Paths written since the start, and what each secret among them held
  /// before (`null` for nothing), in the wiping allocator.
  final _touched = <String>{};
  final _original = <String, guatiao.Value?>{};

  /// The number of the write of each of [_original], by the same paths.
  final _originalStamps = <String, int>{};

  /// The number of the last write at each path written, which is all that
  /// tells two secrets apart; [_mutated] counts what was taken out too.
  final _secretWrites = <String, int>{};
  final _mutated = <String, int>{};
  var _writes = 0;

  /// Each time a part's schema came to be read: its place, its id and the
  /// paths it holds.
  final _readings = <(String, String, List<String>)>[];

  /// What [isChanged] compares with: what stood as the model was made, and
  /// wherever [settle]d, what stood then.
  _Standing? _beginning;

  /// Held paths written or cleared and then [settle]d: what the host held
  /// there is gone, though they stay secrets.
  final _spent = <String>{};

  /// Secrets taken out with [clearSecret].
  final _cleared = <String>{};

  /// Paths whose values exist and are not shown, in the order given.
  final _held = <String>{};

  final PartFor? _partFor;

  /// The part of each field that has had one, by the field's path.
  final _parts = <String, _PartState>{};

  /// Each part's compiled schema and form, by the field's path and id.
  final _compiled = <String, Map<String, _Compiled>>{};

  /// What a part not chosen holds, by the field's path and its id (`null`
  /// while the field had no part).
  final _kept = <String, Map<String?, _Stash>>{};

  /// The fields that hold a value of their own, no part having been
  /// answered for them, by the round that was first so.
  final _ordinary = <String, int>{};

  /// The rounds of asking, so a field switches at most once in one.
  var _round = 0;
  var _asking = false;
  var _askAgain = false;
  var _compiledCount = 0;
  var _nextId = 0;
  bool _closed = false;

  /// Whether [close] has been called.
  bool get isClosed => _closed;

  /// What will not read as its kind, or breaks a bound, by path.
  Map<String, String> get issues => issuesIn(this, words);

  /// Lays out the members of what is at [path] (`''` for the record), in
  /// sections, in order. [at] is that field's schema, when the caller has
  /// it.
  ///
  /// The members of a part standing beside its field follow that field.
  List<FormGroup> layout([String path = '', FieldSchema? at]) =>
      layoutIn(this, words, path, at);

  List<FormGroup> _layout(FormWords words, String path, FieldSchema? at) {
    final scope = _scopeAt(path, at);
    if (scope == null) return const [];
    final beside = <String, List<String>>{};
    for (final MapEntry(key: place, value: state) in _parts.entries) {
      final compiled = state.compiled;
      if (compiled == null || !state.beside || ownerPath(place) != path) {
        continue;
      }
      final last = parsePath(place).last;
      if (last is KeyStep) beside[last.key] = _besideOrder(compiled);
    }
    final fieldPath = this.fieldPath(path);
    return [
      for (final group in intake.layout(scope.schema, scope.form))
        () {
          final section = (group['section'] as Map?)?.cast<String, Object?>();
          final fields = (group['fields'] as List).cast<String>();
          final id = section?['id'] as String? ?? '';
          final said = words.sectionOf(path, fieldPath, id);
          return FormGroup(
            id: id,
            title: said?.title ?? section?['title'] as String? ?? '',
            help: said?.help ?? section?['description'] as String? ?? '',
            fields: beside.isEmpty
                ? fields
                : [
                    for (final key in fields) ...[key, ...?beside[key]],
                  ],
          );
        }(),
    ];
  }

  /// A beside part's members in the order its own form lays them out.
  List<String> _besideOrder(_Compiled compiled) => compiled.order ??= [
    for (final group in intake.layout(
      compiled.scope.schema,
      compiled.scope.form,
    ))
      ...(group['fields'] as List).cast<String>(),
  ];

  /// The field at [holder] with a ready part beside it declaring [key],
  /// and that part; `null` when none does.
  (String, _Compiled)? _beside(String holder, String key) {
    for (final MapEntry(key: place, value: state) in _parts.entries) {
      final compiled = state.compiled;
      if (compiled != null &&
          state.beside &&
          ownerPath(place) == holder &&
          compiled.schema.member(key) != null) {
        return (place, compiled);
      }
    }
    return null;
  }

  final _nodes = Expando<Map<String, Object?>>();

  /// [raw] as a schema node: the same one each time it is asked for, so
  /// that what is kept for a node is found again.
  Map<String, Object?> _nodeOf(Map<Object?, Object?> raw) =>
      raw is Map<String, Object?>
      ? raw
      : _nodes[raw] ??= raw.cast<String, Object?>();

  /// The schema of the member [key] of what is at [path], whose schema is
  /// [at]: its own, or that of a part standing beside a field there, with
  /// whether it is required, its schema as written and the part's id.
  ({
    FieldSchema schema,
    Map<String, Object?> node,
    bool required,
    _Compiled? part,
    String? partId,
  })?
  _memberOf(String path, FieldSchema at, String key) {
    final own = at.member(key);
    final properties = at.node['properties'];
    final raw = properties is Map ? properties[key] : null;
    if (own != null && raw is Map) {
      return (
        schema: own,
        node: _nodeOf(raw),
        required: at.requiredKeys.contains(key),
        part: null,
        partId: null,
      );
    }
    final found = _beside(path, key);
    if (found == null) return null;
    final (place, compiled) = found;
    final node = (compiled.scope.schemaJson['properties'] as Map)[key] as Map;
    return (
      schema: compiled.schema.member(key)!,
      node: _nodeOf(node),
      required: compiled.schema.requiredKeys.contains(key),
      part: compiled,
      partId: _parts[place]!.id,
    );
  }

  /// The schema of the field at [path]: at each variant on the way, of the
  /// arm the value holds there. Where it holds none, or one the schema does
  /// not know, and for a name that arm does not declare, the first arm that
  /// declares it answers.
  FieldSchema? field(String path) {
    final found = _schemaAt(path);
    return found == null ? null : FieldSchema(_nodeOf(found.node));
  }

  SchemaAt? _schemaAt(String path) {
    final (root, relative) = _rootOf(path);
    final whole = !identical(root, _scope) && relative.isEmpty;
    final List<Step> steps;
    try {
      steps = parsePath(whole ? '' : relative);
    } on FormatException {
      return null;
    }
    return schemaAt(
      root.schemaJson,
      relative,
      steps,
      (depth, tag) => _tagAt(path, steps.length - depth, tag),
      whole: whole,
    );
  }

  /// What the key [tag] holds in the map [up] steps above [path], or `null`.
  Object? _tagAt(String path, int up, String tag) {
    if (_closed) return null;
    var at = path;
    for (var step = 0; step < up; step++) {
      at = ownerPath(at);
    }
    final held = at.isEmpty ? tree : _at(at);
    if (held == null || held.tag != guatiao.Tag.map) return null;
    return held.asMap()[tag]?.toDart();
  }

  /// What [FormWords] takes as the `fieldPath` of [path]: [path] without
  /// its list positions and map keys, `agents[1].env[PATH]` as
  /// `agents.env`. Throws [FormatException] for a path with a `[` that is
  /// off the grammar.
  String fieldPath(String path) => fieldPathOf(
    path,
    (owner) => (owner.isEmpty ? schema : field(owner))?.isOpenMap ?? false,
  );

  /// The groups, lists, maps and entries [path] is in, outermost first, and
  /// [path] itself last when it is one of them: each a path a view draws
  /// with `IntakeFormView(at:)`, spelled as the form spells it, [isEntry]
  /// saying that it is an entry of a list or a map. Open one after the other,
  /// they lead to what [path] names, such as where a refusal is. Where
  /// nothing stands on the way (an entry that is not there, a hidden field),
  /// it ends with what does.
  ///
  /// Throws [FormatException] for a path off the grammar.
  List<({String path, bool isEntry})> placesTo(String path) {
    final places = <({String path, bool isEntry})>[];
    for (final at in prefixesOf(_spelled(path))) {
      final shape = shapeAt(this, at);
      if (shape == null) break;
      final field = shape.field;
      if (field == null) {
        places.add((path: at, isEntry: fieldAt(this, at) == null));
      } else if (_isContainer(at, field.schema)) {
        places.add((path: at, isEntry: field.entry));
      }
    }
    return places;
  }

  /// Whether [path] is that of an entry of a list or a map, not of a field.
  bool _isEntry(String path) {
    if (path.isEmpty) return false;
    if (parsePath(path).last is PositionStep) return true;
    final owner = ownerPath(path);
    return owner.isNotEmpty && field(owner)?.isOpenMap == true;
  }

  /// Whether the entry of variants at [path], of [at], must hold an arm:
  /// all but one that may be `null` and has no `default`.
  bool _entryRequired(String path, FieldSchema at) {
    final owner = field(ownerPath(path));
    final raw =
        owner?.node[parsePath(path).last is PositionStep
            ? 'items'
            : 'additionalProperties'];
    final node = raw is Map ? _nodeOf(raw) : at.node;
    return !_nullWhenUnset(path, true, node, at);
  }

  /// Whether the field at [path], of [schema], is one that holds others.
  bool _isContainer(String path, FieldSchema schema) =>
      schema.hasMembers ||
      schema.isList ||
      schema.isOpenMap ||
      schema.variantTag != null ||
      schema.memberArm != null ||
      schema.oneOrManyArm != null ||
      (schema.arms.any((arm) => arm.isList) &&
          _at(path)?.tag == guatiao.Tag.list);

  /// The form's hints for [key] (a member, or `owner.member` for a
  /// variant's field) of what is at [path].
  FieldHints hints(String path, String key, [FieldSchema? at]) {
    final fields = (_beside(path, key)?.$2.scope ?? _scopeAt(path, at))
        ?.formJson['fields'];
    final found = fields is Map ? fields[key] : null;
    return FieldHints(found is Map ? found.cast<String, Object?>() : const {});
  }

  /// Whether [key] of what is at [path], whose schema is [field], is a
  /// secret or holds one at any depth: by its schema, or by the form
  /// ([FieldHints.masks]).
  bool holdsSecret(
    String path,
    String key,
    FieldSchema field, [
    FieldSchema? at,
  ]) {
    if (_hasSecret(field.node)) return true;
    // An entry of variants, which no form gives hints of its own.
    if (key.isEmpty) return false;
    final own = _ownPart(memberPath(path, key)) ?? _ownPart(_join(path, key));
    if (own != null &&
        (_hasSecret(own.scope.schemaJson) ||
            _hasPasswordWidget(own.scope.formJson))) {
      return true;
    }
    final fields = (_beside(path, key)?.$2.scope ?? _scopeAt(path, at))
        ?.formJson['fields'];
    return fields is Map &&
        fields.entries.any(
          (entry) =>
              isAtOrUnder('${entry.key}', key) &&
              _hasPasswordWidget(entry.value),
        );
  }

  /// Whether [key] of what is at [path] shows now, by what it holds.
  ///
  /// A member of a part standing beside a field is hidden with that field.
  /// A `deprecated` field holding nothing is hidden, unless it is required
  /// or was written since the start: one being emptied stays.
  bool isVisible(String path, String key, [FieldSchema? at]) =>
      _shownBy(path, key, at) && !_leftBehind(path, key, at);

  bool _leftBehind(String path, String key, FieldSchema? at) {
    final (full, declared, required) = _declared(path, key, at);
    return declared?.deprecated == true &&
        !required &&
        _isNothing(_at(full)) &&
        !_held.any((held) => isAtOrUnder(held, full)) &&
        !_touched.any((written) => isAtOrUnder(written, full));
  }

  static bool _isNothing(guatiao.Ref? held) =>
      held == null ||
      held.tag == guatiao.Tag.absent ||
      held.tag == guatiao.Tag.nullValue;

  /// The path of [key] (a member, or `owner.member` for a variant's) of
  /// what is at [path], its schema and whether it is required.
  (String, FieldSchema?, bool) _declared(
    String path,
    String key,
    FieldSchema? at,
  ) {
    final found = at ?? (path.isEmpty ? schema : field(path));
    final unknown = (_join(path, key), null, false);
    // An entry of variants is asked about its arm's fields by itself.
    if (found != null && found.variantTag != null) {
      return _inArm(path, found, _keysOf(key)) ?? unknown;
    }
    final scope = found?.hasMembers == true ? found : found?.memberArm;
    if (scope == null) return unknown;
    final member = _memberOf(path, scope, key);
    if (member != null) {
      return (memberPath(path, key), member.schema, member.required);
    }
    final keys = _keysOf(key);
    if (keys.length < 2) return unknown;
    final variant = scope.member(keys.first);
    if (variant == null) return unknown;
    final owner = memberPath(path, keys.first);
    return _inArm(owner, variant, keys.sublist(1)) ?? unknown;
  }

  /// The keys [key], `member` or `member.inner`, steps through.
  static List<String> _keysOf(String key) => [
    for (final step in parsePath(key)) _keyOf(step),
  ];

  /// [_declared] for [keys], from the variant [at] at [path] down to a field
  /// of the arm chosen there, or of an arm within it; `null` when no arm
  /// declares them.
  (String, FieldSchema?, bool)? _inArm(
    String path,
    FieldSchema at,
    List<String> keys,
  ) {
    final arm = at.variantArm(variantName(path, at));
    final member = arm?.schema.member(keys.first);
    if (arm == null || member == null) return null;
    final here = memberPath(path, keys.first);
    if (keys.length > 1) return _inArm(here, member, keys.sublist(1));
    return (here, member, arm.schema.requiredKeys.contains(keys.first));
  }

  bool _shownBy(String path, String key, FieldSchema? at) {
    final beside = _beside(path, key);
    if (beside != null) {
      final last = parsePath(beside.$1).last;
      if (last is KeyStep && !isVisible(path, last.key, at)) return false;
    }
    final scope = beside?.$2.scope ?? _scopeAt(path, at);
    if (scope == null) return true;
    final held = path.isEmpty ? tree : _at(path);
    if (held != null && held.tag == guatiao.Tag.map) {
      return intake.isVisible(scope.schema, scope.form, key, held);
    }
    final empty = guatiao.Value.map();
    try {
      return intake.isVisible(scope.schema, scope.form, key, empty);
    } finally {
      empty.close();
    }
  }

  _Scope? _scopeAt(String path, [FieldSchema? at]) {
    if (path.isEmpty) return _scope;
    final (root, relative) = _rootOf(path);
    if (!identical(root, _scope) && relative.isEmpty) return root;
    final known = _scopes[path];
    // The arm held on the way may be another than when it was made. A walk
    // asks with one schema for all the members it draws, which tells the arm.
    if (known != null &&
        (!known.varies || at != null && identical(known.asked, at.node))) {
      return known.scope;
    }
    final here = _schemaAt(path);
    final Object? of = here?.node ?? at?.node;
    final varies = here?.varies ?? false;
    if (known != null && identical(known.of, of)) {
      final scope = known.scope;
      _scopes[path] = (of: of, asked: at?.node, varies: varies, scope: scope);
      return scope;
    }
    final found = at ?? field(path);
    final members = found?.hasMembers == true ? found : found?.memberArm;
    if (members == null) return null;
    Map<String, Object?>? formJson;
    // A list's or a map's own form is its entries'.
    final written = _schemaAt(_ownerOfEntry(path))?.narrowed;
    final narrowed = written == null ? null : guatiao.Value.fromDart(written);
    guatiao.Value? assigned;
    try {
      assigned = intake.formFor(
        root.form,
        narrowed ?? root.schema,
        _ownerOfEntry(relative),
      );
    } on guatiao.GuatiaoException {
      assigned = null;
    } finally {
      narrowed?.close();
    }
    if (assigned != null) {
      try {
        formJson = (assigned.toDart() as Map).cast<String, Object?>();
      } finally {
        assigned.close();
      }
    }
    final made = _Scope.of(members.node, formJson);
    known?.scope.close();
    _scopes[path] = (of: of, asked: at?.node, varies: varies, scope: made);
    return made;
  }

  /// A borrowed read-only view of what is at [path], or `null`.
  guatiao.Ref? _at(String path) {
    if (_closed) throw StateError('the model is closed');
    return intake.at(tree, path);
  }

  /// What is at [path] as plain Dart; `guatiao.absent` when nothing is.
  Object? read(String path, {guatiao.Numbers numbers = guatiao.Numbers.auto}) {
    final at = _at(path);
    return at == null ? guatiao.absent : at.toDart(numbers: numbers);
  }

  /// Whether anything is held at [path], a `null` aside, typed there, or
  /// held by a host (`held`).
  bool holds(String path) =>
      _drafts.containsKey(path) || !_isNothing(_at(path)) || _heldNow(path);

  /// [path] as the form spells it, by what holds each step: a map's entry
  /// `env[KEY]`, a member `tls.ca`. An app may write either for the other.
  String _spelled(String path) {
    var at = '';
    for (final step in parsePath(path)) {
      final owner = at.isEmpty ? schema : field(at);
      at = owner?.isOpenMap ?? false
          ? keyedPath(at, _keyOf(step))
          : switch (step) {
              KeyStep(:final key) => memberPath(at, key),
              PositionStep(:final position) => entryPath(at, position),
            };
    }
    return at;
  }

  /// Takes in that a host holds [given] and gives no value for it. What it
  /// lies in exists then too: the groups, lists and entries on the way are
  /// made where the value has none. An entry of a list stays as an empty
  /// one, so those after it keep their places.
  void _takeHeld(String given) {
    final path = _spelled(given);
    final steps = parsePath(path);
    guatiao.Ref at = tree;
    for (var i = 0; i < steps.length; i++) {
      final step = steps[i];
      final last = i == steps.length - 1;
      Object? fresh() => last
          ? null
          : steps[i + 1] is PositionStep
          ? <Object?>[]
          : <String, Object?>{};
      if (at.tag == guatiao.Tag.list && step is PositionStep) {
        final list = at.asList();
        while (list.length <= step.position) {
          list.add(fresh());
        }
        if (last || list[step.position].tag == guatiao.Tag.nullValue) {
          list[step.position] = fresh();
        }
      } else if (at.tag == guatiao.Tag.map) {
        final map = at.asMap();
        final key = _keyOf(step);
        final there = map[key];
        if (last) {
          if (there != null) map.remove(key);
        } else if (there == null || there.tag == guatiao.Tag.nullValue) {
          map[key] = fresh();
        }
      }
      if (last) break;
      final next = _existing(at, step);
      // A word or a text stands where the held one would lie: nothing is
      // made in its place.
      if (next == null) break;
      at = next;
    }
    _held.add(path);
  }

  /// Empties [path], a secret's: an entry of a list keeps its place, so what
  /// follows it does not move into it.
  void _empty(String path) {
    final owner = ownerPath(path);
    final at = owner.isEmpty ? tree : _at(owner);
    final last = parsePath(path).last;
    if (at != null && at.tag == guatiao.Tag.list && last is PositionStep) {
      // [_at] lends a read-only view, so the write goes by path.
      if (last.position < at.asList().length) _put(path, null);
    } else {
      _remove(path);
    }
  }

  /// Whether an entry of what is at [path] is itself held by a host now.
  bool _holdsEntries(String path) =>
      _held.any((held) => ownerPath(held) == path && _untouched(held));

  /// Whether [path] is held by a host and nothing at, above or under it
  /// was written since.
  bool _heldNow(String path) => _held.contains(path) && _untouched(path);

  /// Whether [path] is at or under a path [_heldNow] holds.
  bool _underHeld(String path) =>
      _held.any((held) => isAtOrUnder(path, held) && _untouched(held));

  /// The held paths left untouched, in the order given.
  List<String> _heldUntouched() => [
    for (final path in _held)
      if (_untouched(path)) path,
  ];

  /// A copy of the tree with [placeholder] at every held path left
  /// untouched, or `null` when there is none; throws [StateError] naming
  /// the first when there is no [placeholder].
  guatiao.Value? _withPlaceholders(String? placeholder) {
    final held = _heldUntouched();
    if (held.isEmpty) return null;
    if (placeholder == null) {
      throw StateError(
        '${held.first} is held and untouched: give a placeholder for it',
      );
    }
    final copy = guatiao.Value.sensitive(tree);
    try {
      for (final path in held) {
        _putIn(copy, path, placeholder);
      }
      return copy;
    } catch (_) {
      copy.close();
      rethrow;
    }
  }

  /// What a text box shows for [path]: the text as typed when it did not
  /// read as its kind, else the text of what is held, a number as its
  /// exact text and anything with no one-line spelling as JSON. A `null` is
  /// no text, except in a field of no declared kind.
  String? text(String path) {
    final draft = _drafts[path];
    if (draft != null) return draft;
    final at = _at(path);
    if (at?.tag == guatiao.Tag.nullValue && field(path)?.isAny != true) {
      return null;
    }
    return _textOf(at);
  }

  static String? _textOf(guatiao.Ref? at) {
    if (at == null) return null;
    switch (at.tag) {
      case guatiao.Tag.string:
        return at.toDart() as String;
      case guatiao.Tag.number:
        return at.toDart(numbers: guatiao.Numbers.text) as String;
      case guatiao.Tag.boolean:
        return at.toDart() == true ? 'true' : 'false';
      case guatiao.Tag.list:
      case guatiao.Tag.map:
      case guatiao.Tag.nullValue:
        try {
          return jsonEncode(at.toDart());
        } on JsonUnsupportedObjectError {
          return null;
        }
      case guatiao.Tag.bytes:
      case guatiao.Tag.absent:
        return null;
    }
  }

  /// Sets the field at [path] from what a person typed, read as [at] (the
  /// field's schema, found by [path] when not given) says it holds; an
  /// empty or `null` text clears it.
  void setText(String path, String? text, {FieldSchema? at}) {
    final schema = at ?? field(path) ?? FieldSchema(const {});
    _touch(path);
    _drafts.remove(path);
    _issues.remove(path);
    if (text == null || text.isEmpty) {
      _remove(path);
      _unwrote(path);
      _dropEmptied(ownerPath(path));
    } else if (schema.isAny && text == _textOf(_at(path))) {
      // An untouched value of no declared kind keeps the kind it came as.
    } else if (schema.arms.any((arm) => arm.isList) &&
        schema.oneOrManyArm == null &&
        _at(path)?.tag == guatiao.Tag.list &&
        text == _textOf(_at(path))) {
      // An untouched list in an unhandled union stays a list.
    } else {
      final (typed, issue) = _typed(schema, text);
      _wrote(path);
      if (typed is _Untaken) {
        _drafts[path] = text;
        _issues[path] = typed.issue;
        // An entry of a list or map stays where it is, holding nothing.
        if (path.endsWith(']')) {
          _put(path, null);
        } else {
          _remove(path);
        }
      } else {
        _put(path, typed);
        final refused = issue ?? _refusedPlain(path, schema);
        if (refused != null) _issues[path] = refused;
      }
    }
    _changed();
  }

  /// Compares [text], typed at [path] as a new password, with [again], its
  /// second typing: while they differ [issues] says so, unless something
  /// else is wrong there. [setText] forgets it, so it is asked after each.
  /// Neither is kept.
  void compareTyped(String path, String text, String again) {
    final said = _issues[path] == _notRepeated;
    if (text == again) {
      if (!said) return;
      _issues.remove(path);
    } else {
      if (!said && _issues.containsKey(path)) return;
      _issues[path] = _notRepeated;
    }
    _changed();
  }

  static String _notRepeated(FormWords words) => words.notRepeated;

  /// What the schema of a plain text or number field at [path] refuses in
  /// what it holds, bounds and lengths beyond `minimum` and `maximum`
  /// included, or `null`.
  Worded? _refusedPlain(String path, FieldSchema at) {
    if (at.arms.isNotEmpty || !(at.isText || at.isInteger || at.isNumber)) {
      return null;
    }
    final held = _at(path);
    if (held == null) return null;
    final known = _fieldSchemas[path];
    final checked = known != null && identical(known.of, at.node)
        ? known
        : (_fieldSchemas[path] = _HeldSchema(at.node, known));
    return _validateAgainst(checked.value, held, at);
  }

  /// Refuses [text] typed into the field at [path] for [reason]: nothing is
  /// held there, the text stays as typed, and [issues] names the reason,
  /// as for text that does not read as its kind.
  void refuse(String path, String text, String reason) {
    _touch(path);
    _wrote(path);
    _drafts[path] = text;
    _issues[path] = (_) => reason;
    // An entry of a list or map stays where it is, holding nothing.
    if (path.endsWith(']')) {
      _put(path, null);
    } else {
      _remove(path);
    }
    _changed();
  }

  /// Sets the field at [path] to [value], plain Dart (`TypedData` for
  /// bytes) or a `guatiao.Ref`, copied. A list written holds new entries.
  void setValue(String path, Object? value) {
    _touch(path);
    _discardPendingWhere((entry) => isAtOrUnder(entry, path));
    _drafts.remove(path);
    _issues.remove(path);
    _ids.removeWhere((key, _) => isAtOrUnder(key, path));
    _dropPartsUnder(path);
    _put(path, value);
    _wrote(path);
    final owner = field(path);
    if (owner?.oneOrManyArm != null) _checkWhole(path, owner!);
    _changed();
  }

  /// A copy of what is at [path], or `null`; the caller closes it. A
  /// secret's copy lives in the wiping allocator.
  guatiao.Value? copyOf(String path) {
    final at = _at(path);
    if (at == null) return null;
    return field(path)?.sensitive == true || tree.isSensitive
        ? guatiao.Value.sensitive(at)
        : at.clone();
  }

  /// Clears what is at [path] and everything under it.
  void remove(String path) {
    _touch(path);
    _forgetUnder(path);
    _remove(path);
    _unwrote(path);
    _dropEmptied(ownerPath(path));
    _changed();
  }

  (Object?, Worded?) _typed(FieldSchema at, String text) {
    if (at.isBool) {
      return switch (text.trim()) {
        'true' => (true, null),
        'false' => (false, null),
        _ => (_Untaken((words) => words.notBoolean), null),
      };
    }
    if (at.isInteger) {
      final trimmed = text.trim();
      if (!RegExp(r'^[+-]?[0-9]+$').hasMatch(trimmed)) {
        return (_Untaken((words) => words.notWhole), null);
      }
      final whole = BigInt.parse(trimmed);
      return (_NumberText(whole.toString()), _outOfBoundsWhole(at, whole));
    }
    if (at.isNumber) {
      final trimmed = text.trim();
      final json = RegExp(r'^-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?$');
      // Decimal text only: `num.tryParse` also reads `0x1F`.
      final decimal = RegExp(
        r'^[+-]?([0-9]+\.?[0-9]*|\.[0-9]+)([eE][+-]?[0-9]+)?$',
      );
      final number = decimal.hasMatch(trimmed)
          ? double.tryParse(trimmed)
          : null;
      if (number == null || !number.isFinite) {
        return (_Untaken((words) => words.notNumber), null);
      }
      final spelled = json.hasMatch(trimmed) ? trimmed : '$number';
      return (_NumberText(spelled), _outOfBounds(at, number));
    }
    if (at.isText) {
      if (at.isBase64 && !_isBase64(text)) {
        return (text, (words) => words.notBase64);
      }
      return (text, null);
    }
    final arms = at.arms;
    if (arms.isNotEmpty) {
      final named = at.wordArm?.choices;
      if (named != null && named.contains(text)) return (text, null);
      final number = at.numberArm;
      if (number != null) return _typed(number, text);
      return (text, null);
    }
    if (at.isAny) {
      try {
        return (jsonDecode(text), null);
      } on FormatException {
        return (text, null);
      }
    }
    return (text, null);
  }

  Worded? _outOfBounds(FieldSchema at, double number) {
    final low = at.minimum;
    final high = at.maximum;
    if (low != null && number < FieldSchema.boundToDouble(low)) {
      return (words) => words.invalid(at, FormRefusal.atLeast(low));
    }
    if (high != null && number > FieldSchema.boundToDouble(high)) {
      return (words) => words.invalid(at, FormRefusal.atMost(high));
    }
    return null;
  }

  /// [_outOfBounds] for an integer, compared exactly however large.
  Worded? _outOfBoundsWhole(FieldSchema at, BigInt number) {
    final low = at.minimum;
    final high = at.maximum;
    final floor = at.minimumWhole;
    final ceiling = at.maximumWhole;
    if (floor != null && number < floor) {
      return (words) => words.invalid(at, FormRefusal.atLeast(low!));
    }
    if (ceiling != null && number > ceiling) {
      return (words) => words.invalid(at, FormRefusal.atMost(high!));
    }
    return null;
  }

  static bool _isBase64(String text) {
    final compact = text.replaceAll(RegExp(r'\s'), '');
    if (compact.length % 4 != 0 ||
        !RegExp(r'^[A-Za-z0-9+/]*={0,2}$').hasMatch(compact)) {
      return false;
    }
    try {
      base64.decode(compact);
      return true;
    } on FormatException {
      return false;
    }
  }

  /// Called once a box's text is taken and before anybody else hears it.
  void Function()? _heard;

  void _changed() {
    if (_closed) return;
    final heard = _heard;
    _heard = null;
    heard?.call();
    _askParts();
    // A part that came to be read is taken into the beginning before
    // anything is written in it.
    final beginning = _beginning;
    if (!_closed &&
        beginning != null &&
        beginning._readings < _readings.length) {
      beginning._catchUp(this, _standingTree(), '');
    }
    if (!_closed) {
      _judgeAgain();
      notifyListeners();
    }
  }

  // --- an app's problems -----------------------------------------------------

  /// What was made of each map of problems, while somebody has the map.
  final _judgements = Expando<Judgement>();
  final _judgedMaps = <WeakReference<Map<String, String>>>[];

  /// The judgement of [given], made of what stands the first time it is asked
  /// for.
  Judgement _judgementOf(Map<String, String> given) {
    final kept = _judgements[given];
    if (kept != null) return kept;
    _judgedMaps.add(WeakReference(given));
    return _judgements[given] = Judgement(this)..live(given);
  }

  /// Looks at each change as it happens, before a listener does: one taken
  /// back at once still counts.
  void _judgeAgain() {
    _judgedMaps.removeWhere((map) => map.target == null);
    for (final map in _judgedMaps) {
      if (map.target case final given?) _judgements[given]?.live(given);
    }
  }

  /// The problems at or under [path] (`''` for all), by path: those of
  /// [given], an app's, not mended yet, and the model's own [issues]. An
  /// app's problem stands for the issue of its path.
  ///
  /// [given] is judged as an [IntakeFormView] given the same map judges it,
  /// and the judgement is one: what is mended goes for both. Listen to the
  /// model to hear that it changed. Throws [FormatException] for a path off
  /// the grammar.
  Map<String, String> problemsIn(
    String path, [
    Map<String, String> given = const {},
  ]) {
    if (path.isNotEmpty) parsePath(path);
    final app = given.isEmpty || _closed
        ? const <String, String>{}
        : _judgementOf(given).live(given);
    return Map.unmodifiable({
      for (final MapEntry(:key, :value) in app.entries)
        if (isAtOrUnder(key, path)) key: value,
      for (final MapEntry(:key, :value) in issues.entries)
        if (!app.containsKey(key) && isAtOrUnder(key, path)) key: value,
    });
  }

  // --- changes --------------------------------------------------------------

  /// Whether what the model holds differs from what it began with, or last
  /// [settle]d, compared by value, so a change taken back is none. A secret
  /// written or cleared counts whatever its text, since none is kept to
  /// compare with, and a default or a `null` written where nothing was
  /// counts too; an empty list or group is as none. Text in an add box does
  /// not count ([pendingEntries]). Each call compares the whole value.
  bool get isChanged {
    final beginning = _beginning;
    return beginning != null && !standingOf(this).stands(beginning, '');
  }

  /// Makes what is held now, at [path] or everywhere (`''`), the beginning
  /// [isChanged] compares with: after a save, or for a value the app puts in
  /// itself. A secret there is from now on the one [keepSecret] puts back,
  /// and one cleared is gone. A path inside an entry of a list or a map that
  /// the beginning does not have takes nothing: that entry stays a change as
  /// a whole. Throws [FormatException] for a path off the grammar.
  void settle([String path = '']) {
    final at = _spelled(path);
    if (_insideNewEntry(parsePath(at).toList())) return;
    bool under(String other) => isAtOrUnder(other, at);
    for (final key in _original.keys.toList()) {
      if (!under(key) && !isAtOrUnder(at, key)) continue;
      _original.remove(key)?.close();
      _originalStamps.remove(key);
    }
    _cleared.removeWhere(under);
    for (final held in _held) {
      if (!under(held) || _untouched(held)) continue;
      _spent.add(held);
      _touched.add(held);
    }
    // A secret written before counts as held since the beginning, so one in
    // a hidden field stays in [shownValue]. A held one stays written.
    _touched.removeWhere(
      (written) =>
          under(written) &&
          _isSecret(written) &&
          !_held.any(
            (held) => isAtOrUnder(held, written) || isAtOrUnder(written, held),
          ),
    );
    final now = _standingTree();
    final was = _beginning?._node;
    _beginning = _Standing(
      at.isEmpty ? now : _patched(was, now, parsePath(at).toList()),
      _writes,
      _readings.length,
    );
    _changed();
  }

  _Standing _standing() =>
      _Standing(_standingTree(), _writes, _readings.length);

  /// What is kept of the beginning, written out.
  @visibleForTesting
  String get debugBeginning => '${_beginning?._node}';

  // --- parts ----------------------------------------------------------------

  /// Asks for every shown field's part again, as after a change: the app
  /// knows more now, such as a schema it was waiting on.
  void partsChanged() => _changed();

  /// At most this many parts nested in one another are asked for.
  static const _deepest = 8;

  /// At most this many passes over the fields in one round of asking.
  static const _passes = 64;

  /// Asks [_partFor] for every field, again after each answer that
  /// changes what is shown, until the answers stand.
  void _askParts() {
    final partFor = _partFor;
    if (partFor == null || _closed) return;
    if (_asking) {
      _askAgain = true;
      return;
    }
    _asking = true;
    _round += 1;
    try {
      for (var pass = 0; pass < _passes; pass++) {
        _askAgain = false;
        if (!_askPass(partFor) && !_askAgain) break;
      }
    } finally {
      _asking = false;
    }
  }

  /// One pass over the fields; answers whether an answer changed
  /// what is shown, which ends the pass.
  bool _askPass(PartFor partFor) {
    for (final visit in _walk()) {
      // An entry is the list's or the map's to hold, not a part's.
      if (visit.entry || visit.depth >= _deepest) continue;
      final answer = partFor(_slotOf(visit, words));
      if (_closed) return false;
      if (_apply(visit, answer) || _askAgain) return true;
    }
    return false;
  }

  /// Every field that shows now, at any depth, in the order a view draws
  /// them, folded or scrolled away included; a hidden field and what is under
  /// it are not. The entries of a list or a map of values are no fields of
  /// their own; an entry of a list or a map of variants is one, its choice,
  /// followed by the fields of the arm it holds. A group holding nothing
  /// lists its fields: [holds] of its [ownerPath] says whether it is there.
  ///
  /// Each slot is the model's own: its `problem` is the model's issue, it
  /// has no `note`, and it is `enabled` unless `readOnly`, whatever a view
  /// was given besides.
  /// [words] gives its titles, help and issues, using [FormModel.words]
  /// when omitted.
  List<FormFieldSlot> fields({FormWords? words}) {
    final chosen = words ?? this.words;
    return [
      for (final visit in _walk(asDrawn: true))
        if (visit.drawn) _slotOf(visit, chosen),
    ];
  }

  /// The slot [_partFor] is asked with for [visit]'s field, and [fields]
  /// lists, by its own schema.
  FormFieldSlot _slotOf(_Visit visit, FormWords words) {
    final declared = visit.declared;
    final text = words.textOf(visit.path, fieldPath(visit.path), declared);
    return FormFieldSlot._(
      model: this,
      path: visit.path,
      schema: declared,
      hints: hints(visit.scopePath, visit.relative, visit.scopeSchema),
      required:
          visit.required &&
          !_nullWhenUnset(visit.path, true, visit.node, declared),
      enabled: !declared.readOnly,
      title: titleOfField(this, visit.path, declared, words),
      help: text?.help ?? declared.description,
      problem: _issues[visit.path]?.call(words),
      note: null,
      sensitive:
          holdsSecret(
            visit.scopePath,
            visit.relative,
            declared,
            visit.scopeSchema,
          ) ||
          isHeldPath(this, visit.path),
    );
  }

  /// Takes [answer] for [visit]'s field; answers whether what is shown
  /// changed. Another id moves what the field holds aside, under the id
  /// it belonged to, and puts back what the new id held, if anything; a
  /// field switches at most once in a round of asking.
  bool _apply(_Visit visit, FormPart? answer) {
    final place = visit.path;
    final state = _parts[place];
    final id = answer?.id;
    if (answer is FormPartReady) _checkBeside(place, answer, visit.scopeSchema);
    if (state == null) {
      if (answer == null) {
        _ordinary.putIfAbsent(place, () => _round);
        return false;
      }
      // What a field held for no part passes to none chosen after.
      final since = _ordinary.remove(place);
      if (since != null && since < _round && !answer.beside) {
        final held = _take([place], place);
        if (held.isEmpty) {
          held.close();
        } else {
          (_kept[place] ??= {})[null] = held;
        }
      }
      final fresh = _parts[place] = _PartState(id, answer);
      _ready(place, fresh, visit.scopeSchema);
      return true;
    }
    if (state.id == id) {
      final was = state.answer;
      state.answer = answer;
      _ready(place, state, visit.scopeSchema);
      return was.runtimeType != answer.runtimeType ||
          (was is FormPartReady &&
              answer is FormPartReady &&
              was.beside != answer.beside);
    }
    if (state.switchedIn == _round) return false;
    final kept = _kept[place] ??= {};
    kept.remove(state.id)?.close();
    kept[state.id] = _take(
      _regionOf(
        place,
        state,
        beside:
            state.beside || (state.answer != null && (answer?.beside ?? false)),
        holder: visit.scopeSchema,
      ),
      place,
    );
    state
      ..id = id
      ..answer = answer
      ..switchedIn = _round;
    final back = kept.remove(id);
    if (kept.isEmpty) _kept.remove(place);
    if (back != null) _putBack(back);
    _ready(place, state, visit.scopeSchema);
    return true;
  }

  /// Compiles [state]'s answer when it is ready, once per place and id,
  /// and takes in the paths it holds the first time.
  void _ready(String place, _PartState state, FieldSchema holder) {
    final answer = state.answer;
    if (answer is! FormPartReady) {
      state.compiled = null;
      return;
    }
    final byId = _compiled[place] ??= {};
    final compiled = byId[answer.id] ??= _compile(answer);
    final read = !identical(state.compiled, compiled);
    state.compiled = compiled;
    final anchor = answer.beside ? ownerPath(place) : place;
    if (!compiled.heldGiven) {
      compiled.heldGiven = true;
      for (final relative in answer.held) {
        _takeHeld(_join(anchor, relative));
      }
    }
    if (read) {
      _readings.add((
        place,
        answer.id,
        [
          place,
          if (answer.beside)
            for (final key in compiled.schema.memberKeys)
              memberPath(anchor, key),
        ],
      ));
    }
  }

  _Compiled _compile(FormPartReady answer) {
    final scope = _Scope.of(answer.schema, answer.form);
    try {
      final problem = intake.check(scope.schema, scope.form);
      if (problem != null) {
        throw StateError(
          'The form of part ${answer.id} does not fit: ${problem['message']}',
        );
      }
    } catch (_) {
      scope.close();
      rethrow;
    }
    _compiledCount += 1;
    return _Compiled(scope);
  }

  /// The paths what [state]'s part holds lies at or under.
  /// For a part beside its field, the holder's members its schema does not
  /// declare, but those another part beside a field there declares.
  List<String> _regionOf(
    String place,
    _PartState state, {
    required bool beside,
    required FieldSchema holder,
  }) {
    if (!beside) return [place];
    final owner = ownerPath(place);
    final held = owner.isEmpty ? tree : _at(owner);
    final keys = <String>{
      if (held != null && held.tag == guatiao.Tag.map) ...held.asMap().keys,
      ...?state.compiled?.schema.memberKeys,
    };
    return [
      for (final key in keys)
        if (holder.member(key) == null &&
            !_parts.entries.any(
              (other) =>
                  other.key != place &&
                  other.value.beside &&
                  ownerPath(other.key) == owner &&
                  other.value.compiled?.schema.member(key) != null,
            ))
          memberPath(owner, key),
    ];
  }

  /// Compiles [answer] for [place] and refuses a part beside its field that
  /// declares a key [holder] declares too.
  void _checkBeside(String place, FormPartReady answer, FieldSchema holder) {
    if (!answer.beside) return;
    final compiled = (_compiled[place] ??= {})[answer.id] ??= _compile(answer);
    for (final key in compiled.schema.memberKeys) {
      if (holder.member(key) != null) {
        throw StateError(
          'Part ${answer.id} beside $place declares $key, as its holder does',
        );
      }
    }
  }

  /// Moves what lies at or under [roots] out of the tree and the model, in
  /// the wiping allocator, the part of the field at [place] itself aside.
  _Stash _take(List<String> roots, String place) {
    bool inside(String path) => roots.any((root) => isAtOrUnder(path, root));
    final stash = _Stash();
    for (final box in _addBoxes.toList()) {
      if (box.taking || !inside(box.path)) continue;
      if (box.text.isNotEmpty) stash.boxes.add(box.copy());
      // What draws here next is another part's.
      box.clear();
      box.refused.value = null;
      _dropAddBox(box);
    }
    for (final root in roots) {
      final at = _at(root);
      if (at == null) continue;
      stash.values[root] = guatiao.Value.sensitive(at);
      _remove(root);
    }
    // The field's own part stays: it is what is switching.
    void move<T>(Map<String, T> from, Map<String, T> to, {bool own = true}) {
      for (final key in from.keys.toList()) {
        if ((own || key != place) && inside(key)) {
          to[key] = from.remove(key) as T;
        }
      }
    }

    void moveSet(Set<String> from, Set<String> to) {
      for (final key in from.toList()) {
        if (inside(key) && from.remove(key)) to.add(key);
      }
    }

    move(_drafts, stash.drafts);
    move(_issues, stash.issues);
    move(_ids, stash.ids);
    move(_original, stash.original);
    move(_originalStamps, stash.originalStamps);
    move(_secretWrites, stash.written);
    move(_parts, stash.parts, own: false);
    move(_kept, stash.kept, own: false);
    move(_ordinary, stash.ordinary, own: false);
    moveSet(_touched, stash.touched);
    moveSet(_cleared, stash.cleared);
    moveSet(_held, stash.held);
    moveSet(_spent, stash.spent);
    _dropCachesWhere(inside);
    return stash;
  }

  /// Puts what [stash] holds back in the tree and the model.
  void _putBack(_Stash stash) {
    for (final MapEntry(:key, :value) in stash.values.entries) {
      _put(key, value);
      value.close();
    }
    stash.values.clear();
    _drafts.addAll(stash.drafts);
    _issues.addAll(stash.issues);
    _ids.addAll(stash.ids);
    _original.addAll(stash.original);
    _originalStamps.addAll(stash.originalStamps);
    _secretWrites.addAll(stash.written);
    _parts.addAll(stash.parts);
    _kept.addAll(stash.kept);
    _ordinary.addAll(stash.ordinary);
    _touched.addAll(stash.touched);
    _cleared.addAll(stash.cleared);
    _held.addAll(stash.held);
    _spent.addAll(stash.spent);
    _addBoxes.addAll(stash.boxes);
    stash.boxes.clear();
  }

  /// Releases the schemas and forms held for paths [where] answers for.
  void _dropCachesWhere(bool Function(String path) where) {
    for (final key in _scopes.keys.toList()) {
      if (where(key)) _scopes.remove(key)?.scope.close();
    }
    for (final key in _oneOrManySchemas.keys.toList()) {
      if (where(key)) _oneOrManySchemas.remove(key)?.close();
    }
    for (final key in _fieldSchemas.keys.toList()) {
      if (where(key)) _fieldSchemas.remove(key)?.value.close();
    }
  }

  /// The ready part whose own value [path] lies at or under (the deepest),
  /// with [path] relative to it; the record's own and [path] when none.
  (_Scope, String) _rootOf(String path) {
    _Scope found = _scope;
    var relative = path;
    var longest = -1;
    for (final MapEntry(key: place, value: state) in _parts.entries) {
      final compiled = state.compiled;
      if (compiled == null) continue;
      if (!state.beside) {
        if (place.length > longest && isAtOrUnder(path, place)) {
          found = compiled.scope;
          relative = _relative(place, path);
          longest = place.length;
        }
        continue;
      }
      final holder = ownerPath(place);
      for (final key in compiled.schema.memberKeys) {
        final root = memberPath(holder, key);
        if (root.length > longest && isAtOrUnder(path, root)) {
          found = compiled.scope;
          relative = _relative(holder, path);
          longest = root.length;
        }
      }
    }
    return (found, relative);
  }

  /// The ready part at [place] drawn as the field's own value, or `null`.
  _Compiled? _ownPart(String place) {
    final state = _parts[place];
    return state == null || state.beside ? null : state.compiled;
  }

  /// [path], at or under [anchor], written from [anchor].
  static String _relative(String anchor, String path) {
    if (path == anchor) return '';
    if (anchor.isEmpty) return path;
    final rest = path.substring(anchor.length);
    return rest.startsWith('.') ? rest.substring(1) : rest;
  }

  /// [relative], written from [anchor], as a path from the record.
  static String _join(String anchor, String relative) {
    if (anchor.isEmpty || relative.isEmpty) {
      return anchor.isEmpty ? relative : anchor;
    }
    return relative.startsWith('[') ? '$anchor$relative' : '$anchor.$relative';
  }

  /// How many part schemas this model compiled.
  @visibleForTesting
  int get debugPartsCompiled => _compiledCount;

  /// The native values the parts hold now: their schemas and forms, and
  /// what is kept for the ids not chosen.
  @visibleForTesting
  List<guatiao.Value> get debugPartMemory => [
    for (final byId in _compiled.values)
      for (final compiled in byId.values) ...[
        compiled.scope.schema,
        compiled.scope.form,
      ],
    for (final byId in _kept.values)
      for (final stash in byId.values) ...stash.memory,
  ];

  // --- a group emptied again ----------------------------------------------

  /// Takes out the group at [path], and those around it, where an emptied or
  /// removed field left nothing in them, putting back a `null` the beginning
  /// had there.
  void _dropEmptied(String path) {
    for (var at = path; at.isNotEmpty; at = ownerPath(at)) {
      if (!(field(at)?.hasMembers ?? false) || !_isEmptied(at)) return;
      if (_began(at) == null) {
        _remove(at);
      } else {
        _put(at, null);
      }
    }
  }

  /// Whether nothing is left at [path] to keep: an empty list or map, or a
  /// group holding only such. An entry of a list or a map stays, and so does
  /// what the beginning had, [setValue] wrote or a host holds.
  bool _isEmptied(String path) {
    final held = _at(path);
    final list = held?.tag == guatiao.Tag.list;
    if (!list && held?.tag != guatiao.Tag.map) return false;
    final owner = ownerPath(path);
    final was = _began(path);
    if ((owner.isNotEmpty && _keysEntries(owner)) ||
        // A `null` there was no group.
        (was != null && was.leaf == null) ||
        _wasWritten(path) ||
        _held.any((other) => isAtOrUnder(other, path))) {
      return false;
    }
    if (list) return held!.asList().length == 0;
    final keys = held!.asMap().keys;
    final schema = field(path);
    if (schema?.isOpenMap ?? false) return keys.isEmpty;
    return (schema?.hasMembers ?? false) &&
        keys.every((key) => _isEmptied(memberPath(path, key)));
  }

  /// Whether [setValue] wrote what is at [path], itself or a group around it.
  /// Adding an entry writes no group inside it.
  bool _wasWritten(String path) {
    for (var at = path; at.isNotEmpty; at = ownerPath(at)) {
      final owner = ownerPath(at);
      if (owner.isNotEmpty && _keysEntries(owner)) return false;
      if (_secretWrites.containsKey(at)) return true;
    }
    return false;
  }

  /// What the beginning has at [path], its list entries found by their ids.
  _Node? _began(String path) {
    if (path.isEmpty) return _beginning?._node;
    final owner = ownerPath(path);
    final was = _began(owner);
    if (was == null || was.unread != null) return null;
    final step = parsePath(path).last;
    final entries = was.entries;
    if (step is PositionStep && entries != null) {
      final ids = entryIds(owner);
      if (step.position >= ids.length) return null;
      final found = was.ids!.indexOf(ids[step.position]);
      return found < 0 ? null : entries[found];
    }
    return was.members?[_keyOf(step)];
  }

  // --- writing the tree ---------------------------------------------------

  void _put(String path, Object? value) => _putIn(tree, path, value);

  /// Writes [value] at [path] under [root], making what holds it.
  void _putIn(guatiao.Ref root, String path, Object? value) {
    final steps = parsePath(path);
    guatiao.Ref at = root;
    for (var i = 0; i < steps.length - 1; i++) {
      at = _child(at, steps[i], steps[i + 1]);
    }
    _set(at, steps.last, value);
  }

  guatiao.Ref _child(guatiao.Ref at, Step step, Step next) {
    Object fresh() => next is PositionStep ? <Object?>[] : <String, Object?>{};
    bool container(guatiao.Ref ref) =>
        ref.tag == guatiao.Tag.map || ref.tag == guatiao.Tag.list;
    if (at.tag == guatiao.Tag.list && step is PositionStep) {
      final list = at.asList();
      if (step.position < list.length) {
        final child = list[step.position];
        if (container(child)) return child;
        list[step.position] = fresh();
        return list[step.position];
      }
      if (step.position != list.length) {
        throw RangeError.index(step.position, list, 'position');
      }
      list.add(fresh());
      return list[step.position];
    }
    final map = at.asMap();
    final key = _keyOf(step);
    final child = map[key];
    if (child != null && container(child)) return child;
    map[key] = fresh();
    return map[key]!;
  }

  static String _keyOf(Step step) => switch (step) {
    KeyStep(:final key) => key,
    PositionStep(:final key) => key,
  };

  void _set(guatiao.Ref at, Step step, Object? value) {
    if (value is _NumberText) {
      final number = guatiao.Value.number(value.text);
      try {
        _set(at, step, number);
      } finally {
        number.close();
      }
      return;
    }
    if (at.tag == guatiao.Tag.list && step is PositionStep) {
      final list = at.asList();
      if (step.position < list.length) {
        list[step.position] = value;
      } else if (step.position == list.length) {
        list.add(value);
      } else {
        throw RangeError.index(step.position, list, 'position');
      }
      return;
    }
    at.asMap()[_keyOf(step)] = value;
  }

  void _remove(String path) => _removeIn(tree, path);

  /// Takes out what is at [path] under [root]; nothing when nothing is.
  void _removeIn(guatiao.Ref root, String path) {
    final steps = parsePath(path);
    guatiao.Ref? at = root;
    for (var i = 0; i < steps.length - 1 && at != null; i++) {
      at = _existing(at, steps[i]);
    }
    if (at == null) return;
    final last = steps.last;
    if (at.tag == guatiao.Tag.list && last is PositionStep) {
      final list = at.asList();
      if (last.position < list.length) list.removeAt(last.position);
    } else if (at.tag == guatiao.Tag.map) {
      // Removing a key that is not there is an error for the map, and a
      // no-op here.
      final map = at.asMap();
      final key = _keyOf(last);
      if (map.containsKey(key)) map.remove(key);
    }
  }

  guatiao.Ref? _existing(guatiao.Ref at, Step step) {
    if (at.tag == guatiao.Tag.list && step is PositionStep) {
      final list = at.asList();
      return step.position < list.length ? list[step.position] : null;
    }
    if (at.tag == guatiao.Tag.map) return at.asMap()[_keyOf(step)];
    return null;
  }

  /// Forgets what was typed and refused at and under [path]; with [keepBox]
  /// the box adding to [path] keeps its text, as when one entry is taken out.
  void _forgetUnder(String path, {bool keepBox = false}) {
    _discardPendingWhere(
      (at) => isAtOrUnder(at, path) && !(keepBox && at == path),
    );
    _drafts.removeWhere((key, _) => isAtOrUnder(key, path));
    _issues.removeWhere((key, _) => isAtOrUnder(key, path));
    _ids.removeWhere((key, _) => isAtOrUnder(key, path));
    _dropPartsUnder(path);
  }

  // --- lists ----------------------------------------------------------------

  /// The add boxes typed in or drawn now.
  final _addBoxes = <_AddText>{};

  /// Adds the text of every add box as though Enter had been pressed, one
  /// in a part closed now too. Returns the paths and messages of the entries
  /// still unfinished. Call before checking or reading the value to save.
  Map<String, String> commitPendingEntries() {
    final refused = <String, String>{};
    for (final box in _addBoxes.toList()) {
      // An add may move or drop another box.
      if (!_addBoxes.contains(box) || !_isPending(box)) continue;
      if (takeAddBox(this, box) case final problem?) {
        refused[box.path] = problem;
      }
    }
    return Map.unmodifiable(refused);
  }

  /// The paths of the add boxes holding text [commitPendingEntries] would
  /// try to add, in the order they are drawn. Looking changes nothing and
  /// tells no listener. Paths alone: the text may be a secret.
  List<String> get pendingEntries {
    final waiting = {
      for (final box in _addBoxes)
        if (_isPending(box)) box.path,
    };
    if (waiting.isEmpty) return const [];
    final found = <String>[];
    // A container's own box is drawn under what is in it.
    final inside = <String>[];
    for (final visit in _walk(asDrawn: true)) {
      while (inside.isNotEmpty && !isAtOrUnder(visit.path, inside.last)) {
        found.add(inside.removeLast());
      }
      if (waiting.contains(visit.path)) inside.add(visit.path);
    }
    found.addAll(inside.reversed);
    return List.unmodifiable({...found, ...waiting});
  }

  /// Whether [commitPendingEntries] would try to add what [box] holds. A
  /// field hidden now keeps its text until it is shown.
  bool _isPending(_AddText box) =>
      box.text.trim().isNotEmpty &&
      !box.taking &&
      box.take != null &&
      (box.boxes > 0 || _shows(box.path));

  /// Clears unfinished add boxes and their refusals, for undo or reload.
  void discardPendingEntries() => _discardPendingWhere((_) => true);

  /// Whether a view draws a control for [path], in a part closed or not.
  bool _shows(String path) => _walk(asDrawn: true).any(
    (visit) =>
        visit.path == path &&
        !visit.hidden &&
        !_heldNow(path) &&
        (visit.part?.answer == null || visit.part?.compiled != null),
  );

  void _discardPendingWhere(bool Function(String path) where) {
    for (final box in _addBoxes.toList()) {
      // Not the one whose own add this is.
      if (!box.taking && where(box.path)) _clearAddBox(box);
    }
  }

  void _clearAddBox(_AddText box) {
    box.clear();
    box.refused.value = null;
    if (box.boxes == 0) _dropAddBox(box);
  }

  /// Forgets [box]; one still drawn is released by its last box.
  void _dropAddBox(_AddText box) {
    _addBoxes.remove(box);
    if (box.boxes == 0) box.dispose();
  }

  /// How many entries the list at [path] holds (one when a one-or-many field
  /// holds a single value).
  int lengthOf(String path) {
    final at = _at(path);
    if (at == null) return 0;
    if (at.tag == guatiao.Tag.list) return at.asList().length;
    if (at.tag != guatiao.Tag.absent &&
        at.tag != guatiao.Tag.nullValue &&
        field(path)?.oneOrManyArm != null) {
      return 1;
    }
    return 0;
  }

  /// The positions of the list at [path], in order.
  List<int> positions(String path) =>
      List<int>.generate(lengthOf(path), (at) => at);

  /// A stable identity per entry of the list at [path], for a widget's
  /// key: an entry keeps its identity when one before it is removed.
  List<int> entryIds(String path) {
    final length = lengthOf(path);
    final known = _ids[path];
    if (known != null && known.length == length) return List.of(known);
    return List.of(_ids[path] = List<int>.generate(length, (_) => _nextId++));
  }

  /// A name for where the field at [path] is, to compare and to key by; it is
  /// no path. It stays while entries before it are removed, added or moved (a
  /// list's entry by its [entryIds], a map's by its key), and two different
  /// fields never have the same one: not an entry and one added in its place
  /// in a list, nor a field of an arm or a part and one of the same name in
  /// another. Throws [FormatException] for a path off the grammar.
  String placeOf(String path) => entryPlace(path, entryIds, _through);

  /// The parts and the arm that [step] from [owner] goes into, if any.
  String? _through(String owner, Step step) {
    final key = _keyOf(step);
    final beside = _beside(owner, key);
    final own = _parts[owner];
    final schema = owner.isEmpty ? null : field(owner);
    final through = [
      if (beside != null) _parts[beside.$1]!.answer!.id,
      if (own != null && !own.beside && own.compiled != null) own.answer!.id,
      if (schema?.variantTag != null) variantName(owner, schema!),
    ];
    return through.isEmpty ? null : jsonEncode(through);
  }

  /// Adds [value] to the end of the list at [path], making the list when
  /// there is none, and answers the path of the entry added. For a
  /// one-or-many field, one entry is written as the value itself and two or
  /// more as a list: the first is reached by [path], until a second makes it
  /// `path[0]`.
  String addToList(String path, Object? value, {FieldSchema? schema}) {
    final owner = schema ?? field(path);
    final ids = entryIds(path);
    if (owner?.oneOrManyArm != null) {
      final held = _at(path);
      var added = path;
      if (held == null ||
          held.tag == guatiao.Tag.absent ||
          held.tag == guatiao.Tag.nullValue ||
          (held.tag == guatiao.Tag.list && held.asList().isEmpty)) {
        _put(path, value);
        _wrote(path);
        _ids[path] = [_nextId++];
      } else if (held.tag == guatiao.Tag.list) {
        added = entryPath(path, held.asList().length);
        _put(added, value);
        _wrote(added);
        _ids[path] = [...ids, _nextId++];
      } else {
        final first = tree.isSensitive
            ? guatiao.Value.sensitive(held)
            : held.clone();
        try {
          _put(path, <Object?>[]);
          _put(entryPath(path, 0), first);
          added = entryPath(path, 1);
          _put(added, value);
          _wrote(added);
        } finally {
          first.close();
        }
        _ids[path] = [...ids, _nextId++];
      }
      _checkWhole(path, owner!);
      _changed();
      return _added = added;
    }
    final added = entryPath(path, ids.length);
    if (_at(path)?.tag != guatiao.Tag.list) _put(path, <Object?>[]);
    _put(added, value);
    _wrote(added);
    _ids[path] = [...ids, _nextId++];
    _changed();
    return _added = added;
  }

  /// Adds [text], read as [at] says each entry holds, to the end of the
  /// list at [path]. Answers why it was refused, with nothing added, or
  /// `null` once it is added.
  String? addTextToList(
    String path,
    String text, {
    FieldSchema? at,
    FieldSchema? schema,
  }) {
    final refused = _addText(path, text, at: at, schema: schema);
    _answered = refused;
    return refused?.call(words);
  }

  Worded? _addText(
    String path,
    String text, {
    FieldSchema? at,
    FieldSchema? schema,
  }) {
    final owner = schema ?? field(path);
    final oneOrMany = owner?.oneOrManyArm != null;
    final itemSchema =
        at ??
        (oneOrMany ? owner!.oneOrManyArm!.items : owner?.items) ??
        FieldSchema(const <String, Object?>{});
    final (typed, issue) = _typed(itemSchema, text);
    if (typed is _Untaken) return typed.issue;
    if (!oneOrMany) {
      if (issue != null) return issue;
      addToList(path, typed);
      return null;
    }
    final schemas = _schemasForOneOrMany(path, owner!, items: itemSchema);
    final sensitive =
        tree.isSensitive || owner.sensitive || itemSchema.sensitive;
    final candidate = _valueOf(typed, sensitive: sensitive);
    final Worded? refused;
    try {
      refused = _validateAgainst(schemas.items, candidate, itemSchema) ?? issue;
    } finally {
      if (sensitive) candidate.wipe();
      candidate.close();
    }
    if (refused != null) return refused;
    addToList(path, typed, schema: owner);
    return null;
  }

  /// Takes out the entry at position [at] of the list at [path]; the list
  /// stays, empty or not. For a one-or-many field, leaving one entry writes
  /// the value itself and leaving none writes an emptied list.
  void removeFromList(String path, int at, {FieldSchema? schema}) {
    final owner = schema ?? field(path);
    final oneOrMany = owner?.oneOrManyArm != null;
    final ids = entryIds(path);
    if (oneOrMany) {
      final held = _at(path);
      if (held == null ||
          held.tag == guatiao.Tag.absent ||
          held.tag == guatiao.Tag.nullValue) {
        return;
      }
      if (held.tag != guatiao.Tag.list) {
        if (at != 0) return;
        _forgetUnder(path, keepBox: true);
        _put(path, <Object?>[]);
        _unwrote(path);
        _ids[path] = [];
        _checkWhole(path, owner!);
        _dropEmptied(ownerPath(path));
        _changed();
        return;
      }
      final list = held.asList();
      if (at < 0 || at >= list.length) return;
      if (list.length == 1) {
        _forgetUnder(path, keepBox: true);
        _remove(entryPath(path, 0));
        _unwrote(path);
        _ids[path] = [];
        _checkWhole(path, owner!);
        _dropEmptied(ownerPath(path));
        _changed();
        return;
      }
      if (list.length == 2) {
        final keepAt = at == 0 ? 1 : 0;
        final keptId = keepAt < ids.length ? ids[keepAt] : _nextId++;
        final kept = tree.isSensitive
            ? guatiao.Value.sensitive(list[keepAt])
            : list[keepAt].clone();
        _forgetUnder(path, keepBox: true);
        // The one left keeps the number of its own write.
        final stamp = _stamp(entryPath(path, keepAt));
        _unwrote(path);
        if (stamp > 0) _secretWrites[path] = stamp;
        try {
          _put(path, kept);
        } finally {
          kept.close();
        }
        _ids[path] = [keptId];
        _checkWhole(path, owner!);
        _changed();
        return;
      }
    }
    final removed = entryPath(path, at);
    _dropEntry(removed);
    _remove(removed);
    if (at < ids.length) ids.removeAt(at);
    // The entries after it move up one: what was typed or refused for
    // them goes with them.
    final length = lengthOf(path);
    _renumber(path, {
      for (var next = at + 1; next <= length; next++) next: next - 1,
    });
    _ids[path] = ids;
    if (oneOrMany) _checkWhole(path, owner!);
    _dropEmptied(ownerPath(path));
    _changed();
  }

  _OneOrManySchemas _schemasForOneOrMany(
    String path,
    FieldSchema owner, {
    FieldSchema? items,
  }) {
    final cached = _oneOrManySchemas[path];
    // Another arm of a variant may have another field at the same path.
    if (cached != null && identical(cached.of, owner.node)) return cached;
    cached?.close();
    final itemSchema =
        items ??
        owner.oneOrManyArm?.items ??
        FieldSchema(const <String, Object?>{});
    return _oneOrManySchemas[path] = _OneOrManySchemas.from(owner, itemSchema);
  }

  void _checkWhole(String path, FieldSchema owner) {
    final held = _at(path);
    if (held == null || held.tag == guatiao.Tag.absent) {
      _issues.remove(path);
      return;
    }
    final schemas = _schemasForOneOrMany(path, owner);
    final issue = _validateAgainst(schemas.whole, held, owner);
    if (issue == null) {
      _issues.remove(path);
    } else {
      _issues[path] = issue;
    }
  }

  /// What [schema], that of [field], refuses in [value], or `null`.
  Worded? _validateAgainst(
    guatiao.Ref schema,
    guatiao.Ref value,
    FieldSchema field,
  ) {
    final problem = guatiao.validate(schema, value);
    if (problem == null) return null;
    final key = problem['key'] as String? ?? '';
    // The field's own schema is checked as the root, with an empty key:
    // what it expects is said of the field. A refusal of an entry or a
    // member in it names that one in its message.
    final refusal = FormRefusal(
      keyword: problem['keyword'] as String?,
      limit: problem['limit'],
      expected: key.isEmpty ? problem['expected'] as String? : null,
      message: problem['message'] as String? ?? '',
    );
    return (words) => words.invalid(field, refusal);
  }

  static guatiao.Value _valueOf(Object? value, {required bool sensitive}) {
    if (value is _NumberText) {
      final number = guatiao.Value.number(value.text);
      if (!sensitive) return number;
      try {
        return guatiao.Value.sensitive(number);
      } finally {
        number.wipe();
        number.close();
      }
    }
    return sensitive
        ? guatiao.Value.sensitive(value)
        : guatiao.Value.fromDart(value);
  }

  // --- maps -----------------------------------------------------------------

  /// The keys of the open map at [path]: those of entries a host holds, in
  /// the order it named them, then the others as the value holds them. A
  /// held entry keeps its place while a new value is typed for it.
  List<String> mapKeys(String path) {
    final at = _at(path);
    final given = at != null && at.tag == guatiao.Tag.map
        ? at.asMap().keys
        : const <String>[];
    final held = [
      for (final entry in _held)
        if (ownerPath(entry) == path)
          if (parsePath(entry).last case final step
              when _untouched(entry) || given.contains(_keyOf(step)))
            _keyOf(step),
    ];
    if (held.isEmpty) return given;
    return [
      ...held,
      for (final key in given)
        if (!held.contains(key)) key,
    ];
  }

  /// Adds an entry under [key] of the map at [path], holding [value]
  /// (empty text by default); the map is made when there is none.
  ///
  /// A key the map holds already is refused, with nothing changed: the
  /// answer says why. `null` once it is added.
  String? addToMap(String path, String key, [Object? value = '']) {
    if (mapKeys(path).contains(key)) {
      String taken(FormWords words) => words.keyTaken(key);
      _answered = taken;
      return taken(words);
    }
    if (_at(path)?.tag != guatiao.Tag.map) _put(path, <String, Object?>{});
    _put(keyedPath(path, key), value);
    _wrote(keyedPath(path, key));
    _changed();
    _added = keyedPath(path, key);
    return null;
  }

  /// Takes out the entry under [key] of the map at [path].
  void removeFromMap(String path, String key) {
    final entry = keyedPath(path, key);
    _dropEntry(entry);
    _remove(entry);
    _dropEmptied(ownerPath(path));
    _changed();
  }

  // --- one of several -------------------------------------------------------

  /// Whether the field at [path], one of several kinds (`anyOf`), holds
  /// its arm with fields of its own.
  bool usesMemberArm(String path) => _at(path)?.tag == guatiao.Tag.map;

  /// Chooses a word at [path], or with `null` the arm with its own fields;
  /// `''` clears the field.
  void chooseArm(String path, String? word) {
    _touch(path);
    _forgetUnder(path);
    if (word == null) {
      if (!usesMemberArm(path)) {
        _put(path, <String, Object?>{});
        _unwrote(path);
      }
    } else if (word.isEmpty) {
      _remove(path);
      _unwrote(path);
      _dropEmptied(ownerPath(path));
    } else {
      _put(path, word);
      _wrote(path);
    }
    _changed();
  }

  /// The name the tagged variant at [path] holds, or `null`.
  Object? variantName(String path, FieldSchema at) {
    final tag = at.variantTag;
    final held = _at(path);
    if (tag == null || held == null || held.tag != guatiao.Tag.map) {
      return null;
    }
    return held.asMap()[tag]?.toDart();
  }

  /// Picks the arm named [name] of the tagged variant at [path], whose
  /// schema is [at]: what the new arm also declares is kept, the rest
  /// dropped. Of a name the two arms declare otherwise, what cannot stand
  /// under the new one goes too, with what was typed there, and a secret
  /// never goes where it would not be one. `null` clears the field; an entry
  /// of a list or a map stays, holding no arm: as `null` where it may be
  /// that, else as an empty map.
  void chooseVariant(String path, FieldSchema at, Object? name) {
    final arm = at.variantArm(name);
    if (name == null || arm == null) {
      if (!_isEntry(path)) {
        remove(path);
        return;
      }
      _touch(path);
      _forgetUnder(path);
      _put(path, _entryRequired(path, at) ? <String, Object?>{} : null);
      _unwrote(path);
      _changed();
      return;
    }
    _touch(path);
    if (_at(path)?.tag != guatiao.Tag.map) {
      _forgetUnder(path);
      _put(path, <String, Object?>{});
      _unwrote(path);
    }
    final was = at.variantArm(variantName(path, at));
    // By name: what is held, and what may have been typed or cleared.
    final keys = <String>{
      ..._at(path)!.asMap().keys,
      ...?was?.memberKeys,
      ...arm.memberKeys,
    }..remove(arm.tag);
    for (final key in keys) {
      final entry = memberPath(path, key);
      final now = arm.schema.member(key);
      if (now != null) {
        _carry(entry, _memberBefore(at, was, key), now);
        continue;
      }
      final there = _at(path)!.asMap().keys.contains(key);
      _forgetUnder(entry);
      if (there) _takeOut(entry);
    }
    _put(memberPath(path, arm.tag), name);
    _wrote(memberPath(path, arm.tag));
    _changed();
  }

  /// What the variant [at] declared [key] as while it held [arm]: that
  /// arm's, else that of an arm that has it, a secret's before another.
  static FieldSchema? _memberBefore(
    FieldSchema at,
    VariantArm? arm,
    String key,
  ) {
    if (arm?.schema.member(key) case final member?) return member;
    final all = [for (final arm in at.variantArms) ?arm.schema.member(key)];
    return all.where((member) => _hasSecret(member.node)).firstOrNull ??
        all.firstOrNull;
  }

  /// Settles what the model keeps at [path] as a field declared as [was]
  /// becomes one declared as [now]: declared alike, all of it stays as it is.
  /// Else what was typed there goes, and the value unless it stands.
  void _carry(String path, FieldSchema? was, FieldSchema now) {
    if (was == null || _same(was.node, now.node)) return;
    // What was typed, refused or cleared there was the other field's.
    _forgetUnder(path);
    _dropPartsWhere((key) => key == path);
    _forgetOriginals(path);
    if (_at(path) != null && !_carried(path, was, now)) _takeOut(path);
  }

  /// Takes out what is at [path], and the number of its write.
  void _takeOut(String path) {
    _remove(path);
    _unwrote(path);
  }

  /// Whether what is held at [path], for a field declared as [was] (`null`
  /// where it was not declared), stands for one declared as [now]. What is
  /// in a group, a list or a map and does not stand is taken out of it.
  bool _carried(String path, FieldSchema? was, FieldSchema now) {
    if (was != null && _same(was.node, now.node)) return true;
    final held = _at(path)!;
    // It reads as nothing held, whatever the field.
    if (held.tag == guatiao.Tag.nullValue) return true;
    final map = held.tag == guatiao.Tag.map;
    final list = held.tag == guatiao.Tag.list;
    // What each thing in it was declared as and is, and whether [was] holds
    // things the same way; no [after] for a value judged whole.
    FieldSchema? Function(String key)? after;
    FieldSchema? Function(String key) before = (_) => null;
    var alike = false;
    var keyed = true;
    String? tag;
    final object = now.hasMembers ? now : now.memberArm;
    if (now.variantTag case final named?) {
      final name = variantName(path, now);
      final arm = now.variantArm(name);
      // A map holding nothing holds no arm yet.
      if (arm == null) return map && held.asMap().keys.isEmpty;
      tag = named;
      after = arm.schema.member;
      if (was != null && was.variantTag == named) {
        alike = true;
        before = (key) => _memberBefore(was, was.variantArm(name), key);
      }
    } else if (map && object != null) {
      after = object.member;
      final old = was == null || was.hasMembers ? was : was.memberArm;
      if (old != null && old.hasMembers) {
        alike = true;
        before = old.member;
      }
    } else if (map && now.isOpenMap && now.values != null) {
      keyed = false;
      final values = now.values;
      after = (_) => values;
      if (was != null && was.isOpenMap) {
        alike = true;
        final old = was.values;
        before = (_) => old;
      }
    } else if (list && now.items != null) {
      final items = now.items;
      after = (_) => items;
      if (was?.items case final old?) {
        alike = true;
        before = (_) => old;
      }
    }
    // A secret never goes where it would be shown.
    if (was != null &&
        !now.sensitive &&
        (after != null && alike ? was.sensitive : _hasSecret(was.node))) {
      return false;
    }
    final root = _rootOf(path).$1.schemaJson;
    if (after == null) {
      if (now.hasMembers) return false;
      if (now.isBase64 &&
          !now.sensitive &&
          held.tag == guatiao.Tag.string &&
          !_isBase64(held.toDart() as String)) {
        return false;
      }
      return _refusal(now.node, held, false, root: root) == null;
    }
    // A `null` entry stays where the new entries take one.
    final raw = now.node[list ? 'items' : 'additionalProperties'];
    bool refusedNull(String entry) =>
        _at(entry)!.tag == guatiao.Tag.nullValue &&
        !(raw is Map && _takesNull(entry, _nodeOf(raw)));
    final int count;
    if (list) {
      count = held.asList().length;
      for (var i = count - 1; i >= 0; i--) {
        final entry = entryPath(path, i);
        if (!refusedNull(entry) && _carried(entry, before(''), after('')!)) {
          continue;
        }
        final length = lengthOf(path);
        _takeOut(entry);
        _renumber(path, {
          for (var next = i + 1; next < length; next++) next: next - 1,
        });
      }
    } else {
      final keys = held.asMap().keys.toList();
      count = keys.length;
      for (final key in keys) {
        if (key == tag) continue;
        final child = keyed ? memberPath(path, key) : keyedPath(path, key);
        final declared = after(key);
        if (declared == null ||
            !keyed && refusedNull(child) ||
            !_carried(child, before(key), declared)) {
          _takeOut(child);
        }
      }
    }
    final left = _at(path)!;
    // Emptied, it is as none.
    if (count > 0 &&
        (list ? left.asList().length : left.asMap().keys.length) == 0) {
      return false;
    }
    if (!list && keyed) return true;
    // A list or a map says of itself how many it takes; one of groups or of
    // variants leaves its entries to their own fields.
    final entries = list ? now.items : now.values;
    final walked =
        entries != null && (entries.hasMembers || entries.variantTag != null);
    return _refusal(now.node, left, walked, root: root) == null;
  }

  // --- the whole value ------------------------------------------------------

  /// The value entered so far as plain Dart, with [issues] given every
  /// entry of [this.issues].
  ///
  /// A required field whose schema takes `null` and gives no `default` is
  /// written as `null` while it holds nothing.
  ///
  /// [placeholder] is written at every path held by a host (`held`) and left
  /// untouched; with none, such a path throws [StateError] naming it, since
  /// leaving it out would remove it.
  Map<String, Object?> value({
    Map<String, String>? issues,
    String? placeholder,
  }) {
    var copy = _withPlaceholders(placeholder);
    issues?.addAll(this.issues);
    try {
      final nulls = _unsetNulls();
      if (nulls.isNotEmpty) {
        copy ??= _copyOfTree();
        for (final path in nulls) {
          _putIn(copy, path, null);
        }
      }
      return ((copy ?? tree).toDart() as Map).cast<String, Object?>();
    } finally {
      copy?.close();
    }
  }

  /// The part of [value] known to be no secret, as plain Dart in its shape,
  /// for a draft kept where a secret may not be. A list keeps its positions:
  /// an entry with nothing to show is an empty map, or `null`.
  ///
  /// Left out, with nothing said: a field that is a secret by its schema or
  /// its form, or whose entries are; a path a host holds; a key the schema
  /// does not declare; a list or a map where the schema describes none, and
  /// any value where it names no kind; a variant naming no arm; a field with
  /// a pending or unknown part; and, in a model with `partFor`, what is
  /// inside a hidden field. A map's entry that is a secret has no key here.
  Map<String, Object?> openValue() => _openRecord();

  guatiao.Value _copyOfTree() =>
      tree.isSensitive ? guatiao.Value.sensitive(tree) : tree.clone();

  /// The paths of the fields to be written as `null`: those
  /// [_nullWhenUnset] names that hold nothing, in an object the value holds.
  /// Text typed there that did not read is left out, as [issues] names it.
  List<String> _unsetNulls({bool shownOnly = false}) => [
    for (final visit in _walk())
      if (!(shownOnly && visit.hidden) &&
          _at(visit.path) == null &&
          !_drafts.containsKey(visit.path) &&
          !_underHeld(visit.path) &&
          _isObjectAt(ownerPath(visit.path)) &&
          _nullWhenUnset(visit.path, visit.required, visit.node, visit.schema))
        visit.path,
  ];

  /// Whether an object is at [path]: a member is written into one, and none
  /// is made for it.
  bool _isObjectAt(String path) =>
      path.isEmpty || _at(path)?.tag == guatiao.Tag.map;

  /// Whether the field at [path], which its holder [required], is there as
  /// `null` while it holds nothing: its schema [node] takes `null`, and [at]
  /// gives no `default` to stand for it.
  bool _nullWhenUnset(
    String path,
    bool required,
    Map<String, Object?> node,
    FieldSchema at,
  ) => required && !at.hasDefault && _takesNull(path, node);

  /// How often the library was asked whether a node takes `null`.
  @visibleForTesting
  int debugNullsAsked = 0;

  /// Whether the member at [path] described by [node] may be `null`: asked
  /// once for a node, and kept with the schema that holds it.
  bool _takesNull(String path, Map<String, Object?> node) {
    final scope = _rootOf(path).$1;
    return scope.takesNull[node] ??= _admitsNull(node, scope.schemaJson, {});
  }

  /// Whether [node], a schema under [root], takes `null`. The library
  /// accepts any value where it reads no kind, so a list of types, a `$ref`
  /// and the schemas of `allOf` and `anyOf` are read here first; [seen]
  /// holds the references followed to [node].
  bool _admitsNull(Object? node, Map<String, Object?> root, Set<String> seen) {
    if (node is! Map) return node == true;
    bool admits(Object? each) => _admitsNull(each, root, seen);
    if (node['type'] case final List<Object?> types
        when !types.contains('null')) {
      return false;
    }
    if (node[r'$ref'] case final Object ref) {
      if (ref is! String ||
          seen.contains(ref) ||
          !_admitsNull(_definition(root, ref), root, {...seen, ref})) {
        return false;
      }
    }
    if (node['allOf'] case final List<Object?> all when !all.every(admits)) {
      return false;
    }
    if (node['anyOf'] case final List<Object?> arms when !arms.any(admits)) {
      return false;
    }
    // Asked as a member of an object, since a schema of an object or of no
    // declared kind refuses a `null` that is the whole value.
    debugNullsAsked++;
    final checked = guatiao.Value.fromDart({
      'type': 'object',
      'properties': {'member': node},
    });
    final nothing = guatiao.Value.fromDart(const {'member': null});
    try {
      return guatiao.validate(checked, nothing) == null;
    } finally {
      checked.close();
      nothing.close();
    }
  }

  /// What the local reference [ref] names among [root]'s definitions, or
  /// `null`.
  static Object? _definition(Map<String, Object?> root, String ref) {
    for (final under in const [r'$defs', 'definitions']) {
      final prefix = '#/$under/';
      if (!ref.startsWith(prefix)) continue;
      final name = ref
          .substring(prefix.length)
          .replaceAll('~1', '/')
          .replaceAll('~0', '~');
      return switch (root[under]) {
        final Map<Object?, Object?> definitions => definitions[name],
        _ => null,
      };
    }
    return null;
  }

  /// What keeps the value from being saved, by the field's path: text that
  /// did not read as its kind, a `required` field holding nothing and
  /// with no `default`, and what the field's own schema refuses
  /// (`guatiao.validate`). The paths are those the view's `problems` and
  /// [fieldNamedIn] use, so the answer can be shown as `problems`; an
  /// empty map when nothing does.
  ///
  /// Only fields shown now are checked: a hidden field, and everything
  /// under it, is not. A secret holding [placeholder] (what `redact` wrote
  /// for a secret the host keeps) is held, and not checked, nor is an entry
  /// of a list or map of secrets holding it. [except] names
  /// fields the app fills itself, skipped with everything under them. A
  /// key the schema does not declare is not checked. A `pattern` is
  /// checked only by a library built to enforce patterns.
  Map<String, String> check({
    String? placeholder,
    Set<String> except = const {},
  }) {
    final found = <String, String>{};
    final placeholderBytes = placeholder == null
        ? null
        : utf8.encode(placeholder);
    for (final visit in _walk()) {
      final path = visit.path;
      if (visit.hidden) continue;
      if (except.any((skipped) => isAtOrUnder(path, skipped))) continue;
      if (_underHeld(path)) continue;
      switch (visit.part?.answer) {
        case FormPartPending():
          found[path] = words.partPending;
          continue;
        case FormPartUnknown():
          continue;
        default:
      }
      // A field whose part stands beside it holds nothing of its own.
      if (visit.part?.beside == true && visit.part?.compiled != null) continue;
      // A field drawn whole answers for what is typed in its entries too;
      // one whose members are walked answers for itself alone.
      var typed = false;
      for (final MapEntry(:key, :value) in _issues.entries) {
        if (key == path || (!visit.descends && isAtOrUnder(key, path))) {
          found[key] = value(words);
          typed = true;
        }
      }
      if (typed) continue;
      final held = _at(path);
      // An entry of variants answers for itself where no arm is walked, so
      // a `null` there is judged as a value.
      final unset =
          held == null ||
          held.tag == guatiao.Tag.absent ||
          (held.tag == guatiao.Tag.nullValue &&
              _refuses(
                visit.node,
                held,
                visit.descends && !visit.entry,
                root: visit.root,
              ));
      if (unset) {
        if (_needsValue(path, visit.required, visit.schema, node: visit.node)) {
          found[path] = words.needed(visit.schema);
        }
        continue;
      }
      if (visit.entry) {
        if (_entryProblem(visit, held, placeholderBytes) case final problem?) {
          found[path] = problem;
        }
        continue;
      }
      final refused =
          (placeholderBytes != null && visit.secret) || _holdsEntries(path)
          ? _refusalBesides(visit, held, placeholderBytes)
          : _refusal(visit.node, held, visit.descends, root: visit.root);
      if (refused != null) found[path] = refused;
    }
    return found;
  }

  /// The value as the person sees it, as plain Dart: [value] without the
  /// fields hidden now, at any depth (in groups, lists and maps of groups or
  /// of variants, and the arms of unions), with [issues] given those of the fields
  /// shown. A hidden secret held since the start and untouched stays,
  /// since leaving it out would remove it from what is saved. A key the
  /// schema does not declare stays as it is. [placeholder] is written at a
  /// held path as [value] writes it, hidden or not.
  Map<String, Object?> shownValue({
    Map<String, String>? issues,
    String? placeholder,
  }) {
    final copy = _withPlaceholders(placeholder) ?? _copyOfTree();
    try {
      for (final path in _unsetNulls(shownOnly: true)) {
        _putIn(copy, path, null);
      }
      final hidden = <String>[];
      for (final visit in _walk()) {
        if (!visit.hidden) continue;
        hidden.add(visit.path);
        // Hidden for holding nothing: a null stays as it was written.
        if (visit.declared.deprecated && _isNothing(_at(visit.path))) continue;
        if (_underHeld(visit.path)) continue;
        if (_prune(copy, visit.path, visit.schema, secret: visit.secret)) {
          continue;
        }
        _removeIn(copy, visit.path);
      }
      if (issues != null) {
        for (final MapEntry(:key, :value) in _issues.entries) {
          if (!hidden.any((path) => isAtOrUnder(key, path))) {
            issues[key] = value(words);
          }
        }
      }
      return (copy.toDart() as Map).cast<String, Object?>();
    } finally {
      copy.close();
    }
  }

  /// Takes the secret held at [path] out of the value: emptying its box
  /// keeps nothing afterwards, and [keepSecret] takes it back.
  void clearSecret(String path) {
    _touch(path);
    _discardPendingWhere((entry) => isAtOrUnder(entry, path));
    _drafts.remove(path);
    _issues.remove(path);
    _empty(path);
    _unwrote(path);
    _cleared.add(path);
    _dropEmptied(ownerPath(path));
    _changed();
  }

  /// Puts back the secret [path] held before it was first changed, or
  /// cleared with [clearSecret]. Answers whether one was held; when none
  /// was, nothing changes and the answer is `false`.
  bool keepSecret(String path) {
    if (_held.contains(path) && !_spent.contains(path)) {
      // A host holds it: it is put back as held, what was written dropped.
      _cleared.remove(path);
      _spent.removeWhere((held) => isAtOrUnder(held, path));
      _forgetUnder(path);
      _touched.removeWhere((written) => isAtOrUnder(written, path));
      _original.remove(path)?.close();
      _originalStamps.remove(path);
      _empty(path);
      _unwrote(path);
      _changed();
      return true;
    }
    _cleared.remove(path);
    if (!_original.containsKey(path)) return _at(path) != null;
    _discardPendingWhere((entry) => isAtOrUnder(entry, path));
    final original = _original[path];
    _drafts.remove(path);
    _issues.remove(path);
    // A held path stays written, or it would be the host's again.
    if (!_held.contains(path)) _touched.remove(path);
    if (original == null) {
      _changed();
      return false;
    }
    _put(path, original);
    // Put back, it is the secret it was.
    _unwrote(path);
    final stamp = _originalStamps[path] ?? 0;
    if (stamp > _stamp(path)) _secretWrites[path] = stamp;
    _changed();
    return true;
  }

  /// Whether the secret at [path] was taken out with [clearSecret], and
  /// not put back since.
  bool isSecretCleared(String path) => _cleared.contains(path);

  /// Moves the entry at position [from] of the list at [path] to position
  /// [to], the others closing up around it, as `List.insert` after
  /// `removeAt` would. What was typed or refused for an entry, its entry
  /// id and a secret cleared in it move along. Throws [RangeError] for a
  /// position outside the list.
  void moveInList(String path, int from, int to) {
    guatiao.Ref? held = tree;
    for (final step in parsePath(path)) {
      held = held == null ? null : _existing(held, step);
    }
    final length = held != null && held.tag == guatiao.Tag.list
        ? held.asList().length
        : 0;
    RangeError.checkValidIndex(from, null, 'from', length);
    RangeError.checkValidIndex(to, null, 'to', length);
    if (from == to) return;
    final ids = entryIds(path);
    final list = held!.asList();
    final moved = tree.isSensitive
        ? guatiao.Value.sensitive(list[from])
        : list[from].clone();
    try {
      list.removeAt(from);
      list.insert(to, moved);
    } finally {
      moved.close();
    }
    final order = List<int>.generate(length, (at) => at)
      ..removeAt(from)
      ..insert(to, from);
    _renumber(path, {for (var at = 0; at < length; at++) order[at]: at});
    _ids[path] = [for (final old in order) ids[old]];
    _changed();
  }

  /// The keys of [group], a section of what is at [path]; with [asDrawn]
  /// those a view folds come after the rest.
  Iterable<String> _inOrder(
    FormGroup group,
    String path,
    FieldSchema scope,
    bool asDrawn,
  ) {
    if (!asDrawn) return group.fields;
    bool folded(String key) =>
        _memberOf(path, scope, key)?.schema.advanced ?? false;
    return [
      ...group.fields.where((key) => !folded(key)),
      ...group.fields.where(folded),
    ];
  }

  /// Every field the form draws, at any depth, in the order it draws
  /// them (the folded ones last in their section with [asDrawn] alone); a
  /// hidden field is listed and nothing under it is. With [asDrawn] the
  /// fields of a group not set yet are listed too, as a view draws them.
  List<_Visit> _walk({bool asDrawn = false, bool hiddenToo = false}) {
    final out = <_Visit>[];

    void visit(
      String path,
      Map<String, Object?> declaredNode,
      FieldSchema declared, {
      required bool required,
      required bool hidden,
      required String scopePath,
      required FieldSchema scopeSchema,
      required String relative,
      required Map<String, Object?> root,
      required int depth,
      bool entry = false,
    }) {
      final part = _parts[path];
      final own = part == null || part.beside ? null : part.compiled;
      // A ready part drawn as the field's value is the field's schema.
      final node = own?.scope.schemaJson ?? declaredNode;
      final schema = own?.schema ?? declared;
      final inner = own == null ? root : own.scope.schemaJson;
      final innerDepth = own == null ? depth : depth + 1;
      final held = hidden && !hiddenToo ? null : _at(path);
      final isMap = held?.tag == guatiao.Tag.map;
      final isList = held?.tag == guatiao.Tag.list;
      final items = schema.items;
      final values = schema.values;
      final variant = schema.variantTag != null;
      final memberArm = schema.memberArm;
      // An object arm is drawn before what else a union takes.
      final whole =
          memberArm == null &&
          (schema.oneOrManyArm != null ||
              (schema.numberArm != null && schema.wordArm != null));
      // A part not ready holds what it holds, unread.
      final waiting = part?.answer != null && part!.compiled == null;
      bool walked(FieldSchema? entries) =>
          entries != null && (entries.hasMembers || entries.variantTag != null);
      final descends =
          !whole &&
          !waiting &&
          (variant ||
              (memberArm != null && isMap) ||
              schema.hasMembers ||
              (schema.isList && walked(items)) ||
              (schema.isOpenMap && walked(values)));
      out.add(
        _Visit(
          path: path,
          node: node,
          schema: schema,
          declared: declared,
          root: root,
          required: required,
          hidden: hidden,
          descends: descends,
          secret:
              schema.sensitive ||
              items?.sensitive == true ||
              values?.sensitive == true ||
              schema.arms.any(
                (arm) => arm.sensitive || arm.items?.sensitive == true,
              ) ||
              hints(scopePath, relative, scopeSchema).masks,
          scopePath: scopePath,
          scopeSchema: scopeSchema,
          relative: relative,
          depth: depth,
          part: part,
          entry: entry,
        ),
      );
      // A ready part's fields are walked while it holds nothing yet too.
      final unset = asDrawn && held == null && !_heldNow(path);
      if ((hidden && !hiddenToo) ||
          !descends ||
          (held == null && own == null && !unset)) {
        return;
      }
      void members(String at, FieldSchema scope, Map<String, Object?> root) {
        for (final group in layout(at, scope)) {
          for (final key in _inOrder(group, at, scope, asDrawn)) {
            final member = _memberOf(at, scope, key);
            if (member == null) continue;
            visit(
              memberPath(at, key),
              member.node,
              member.schema,
              required: member.required,
              hidden: !isVisible(at, key, scope),
              scopePath: at,
              scopeSchema: scope,
              relative: key,
              root: member.part?.scope.schemaJson ?? root,
              depth: member.part == null ? innerDepth : innerDepth + 1,
            );
          }
        }
      }

      // An entry of a list or a map, of [scope] and declared as [raw]. One
      // of variants is a variant field of its own, which no holder's form
      // gives hints or hides.
      void entryAt(String at, FieldSchema scope, Object? raw) {
        if (scope.variantTag == null) {
          members(at, scope, inner);
          return;
        }
        visit(
          at,
          raw is Map ? _nodeOf(raw) : scope.node,
          scope,
          required: _entryRequired(at, scope),
          hidden: false,
          scopePath: at,
          scopeSchema: scope,
          relative: '',
          root: inner,
          depth: innerDepth,
          entry: true,
        );
      }

      if (variant) {
        final arm = schema.variantArm(variantName(path, schema));
        if (arm == null) return;
        // A variant's fields take their hints and visibility from the
        // variant's owner, as `owner.member`.
        for (final key in arm.memberKeys) {
          final raw = (arm.schema.node['properties'] as Map)[key];
          if (raw is! Map) continue;
          final inner = memberPath(relative, key);
          visit(
            memberPath(path, key),
            _nodeOf(raw),
            arm.schema.member(key)!,
            required: arm.schema.requiredKeys.contains(key),
            hidden: !isVisible(scopePath, inner, scopeSchema),
            scopePath: scopePath,
            scopeSchema: scopeSchema,
            relative: inner,
            root: root,
            depth: depth,
          );
        }
      } else if (memberArm != null) {
        members(path, memberArm, inner);
      } else if (schema.hasMembers) {
        // A view draws the members whatever is held in their place.
        if (isMap || own != null || asDrawn) members(path, schema, inner);
      } else if (schema.isList) {
        if (isList) {
          for (var at = 0; at < held!.asList().length; at++) {
            entryAt(entryPath(path, at), items!, schema.node['items']);
          }
        }
      } else if (isMap) {
        // Drawn with the entries a host holds, which the map may lack.
        for (final key in asDrawn ? mapKeys(path) : held!.asMap().keys) {
          entryAt(
            keyedPath(path, key),
            values!,
            schema.node['additionalProperties'],
          );
        }
      }
    }

    for (final group in layout()) {
      for (final key in _inOrder(group, '', schema, asDrawn)) {
        final member = _memberOf('', schema, key);
        if (member == null) continue;
        visit(
          memberPath('', key),
          member.node,
          member.schema,
          required: member.required,
          hidden: !isVisible('', key),
          scopePath: '',
          scopeSchema: schema,
          relative: key,
          root: member.part?.scope.schemaJson ?? schema.node,
          depth: member.part == null ? 0 : 1,
        );
      }
    }
    return out;
  }

  /// Why [node] refuses [held], or `null`. A field whose members are
  /// checked one by one ([descends]) is checked for what it says of
  /// itself: a list's or a map's count, nothing for a group. [root] is the
  /// schema it is part of, the record's by default.
  String? _refusal(
    Map<String, Object?> node,
    guatiao.Ref held,
    bool descends, {
    Map<String, Object?>? root,
  }) {
    var own = node;
    if (descends) {
      final peeled = FieldSchema(node);
      if (peeled.isList && held.tag == guatiao.Tag.list) {
        own = {...peeled.node, 'items': const <String, Object?>{}};
      } else if (peeled.isOpenMap && held.tag == guatiao.Tag.map) {
        own = {
          ...peeled.node,
          'additionalProperties': const <String, Object?>{},
        };
      } else {
        return null;
      }
    }
    // A field's schema checked alone still finds its root's `$defs`.
    for (final defs in const [r'$defs', 'definitions']) {
      final found = (root ?? schema.node)[defs];
      if (found != null && !own.containsKey(defs)) own = {...own, defs: found};
    }
    final checked = guatiao.Value.fromDart(own);
    try {
      return _validateAgainst(checked, held, FieldSchema(node))?.call(words);
    } finally {
      checked.close();
    }
  }

  /// Why the entry of variants [visit], holding [held], is refused, or
  /// `null`. One holding a map without the tag (a new one is an empty map)
  /// needs an arm chosen; one that is no map, or names no arm, is judged
  /// whole. With an arm, its fields answer each for itself.
  String? _entryProblem(
    _Visit visit,
    guatiao.Ref held,
    List<int>? placeholder,
  ) {
    final tag = visit.schema.variantTag!;
    if (held.tag == guatiao.Tag.map && !held.asMap().keys.contains(tag)) {
      return words.needed(visit.schema);
    }
    final name = variantName(visit.path, visit.schema);
    if (visit.schema.variantArm(name) != null) return null;
    if (placeholder != null && _isText(held, placeholder)) return null;
    return _refusal(visit.node, held, false, root: visit.root);
  }

  /// Whether an unset field needs a value of its own.
  bool _needsValue(
    String path,
    bool required,
    FieldSchema schema, {
    Map<String, Object?>? node,
  }) =>
      required && !schema.hasDefault && !_takesNull(path, node ?? schema.node);

  /// Whether the field at [path], [required] by its holder and declared as
  /// [node], must hold a value: a part drawn as its value says what it takes.
  bool _mustHold(
    String path,
    bool required,
    Map<String, Object?> node,
    FieldSchema declared,
  ) {
    final state = _parts[path];
    final part = state == null || state.beside ? null : state.compiled;
    return required &&
        !_nullWhenUnset(path, true, part?.scope.schemaJson ?? node, declared);
  }

  /// Whether a `null` held at [node] stands for nothing: the schema does
  /// not take `null` there, so it reads as a key not given.
  bool _refuses(
    Map<String, Object?> node,
    guatiao.Ref held,
    bool descends, {
    Map<String, Object?>? root,
  }) => descends || _refusal(node, held, false, root: root) != null;

  /// [_refusal] of a field, for all but what a host holds: the field itself
  /// or entries of a list or map holding [placeholder], and entries named
  /// as held.
  String? _refusalBesides(
    _Visit visit,
    guatiao.Ref held,
    List<int>? placeholder,
  ) {
    bool kept(guatiao.Ref at) =>
        placeholder != null && _isText(at, placeholder);
    if (kept(held)) return null;
    final entries = switch (held.tag) {
      guatiao.Tag.list => [
        for (var at = 0; at < held.asList().length; at++)
          (entryPath(visit.path, at), held.asList()[at]),
      ],
      guatiao.Tag.map => [
        for (final key in held.asMap().keys)
          (keyedPath(visit.path, key), held.asMap()[key]!),
      ],
      _ => const <(String, guatiao.Ref)>[],
    };
    final typed = [
      for (final (path, entry) in entries)
        if (!kept(entry) && !_heldNow(path)) entry,
    ];
    if (visit.descends || typed.length == entries.length) {
      return _refusal(visit.node, held, visit.descends, root: visit.root);
    }
    final whole = visit.schema.oneOrManyArm ?? visit.schema;
    // Two entries both held are not the same secret.
    final own = _refusal(
      {...whole.node, 'uniqueItems': false},
      held,
      true,
      root: visit.root,
    );
    if (own != null) return own;
    final entry = held.tag == guatiao.Tag.list ? whole.items : whole.values;
    if (entry == null) return null;
    for (final each in typed) {
      final refused = _refusal(entry.node, each, false, root: visit.root);
      if (refused != null) return refused;
    }
    return null;
  }

  /// Whether [held] is the text [expected], read where it lives so no copy
  /// of a secret is made.
  static bool _isText(guatiao.Ref held, List<int> expected) =>
      held.tag == guatiao.Tag.string &&
      held.reveal((bytes) {
        if (bytes.length != expected.length) return false;
        for (var at = 0; at < bytes.length; at++) {
          if (bytes[at] != expected[at]) return false;
        }
        return true;
      });

  /// Takes out of [copy] what the hidden field at [path] holds, but for
  /// secrets held since the start and untouched; answers whether anything
  /// under it stays, in which case [path] itself stays too.
  bool _prune(
    guatiao.Value copy,
    String path,
    FieldSchema at, {
    bool secret = false,
  }) {
    final held = intake.at(copy, path);
    if (held == null) return false;
    if (secret || at.sensitive || _isSecret(path)) return _untouched(path);
    if (held.tag == guatiao.Tag.map) {
      final variant = at.variantArm(
        at.variantTag == null ? null : held.asMap()[at.variantTag!]?.toDart(),
      );
      final members = variant?.schema ?? at.memberArm ?? at;
      if (members.hasMembers || variant != null) {
        var kept = false;
        for (final key in held.asMap().keys) {
          final member = members.member(key);
          final inner = memberPath(path, key);
          if (key == variant?.tag) continue;
          if (member != null && _prune(copy, inner, member)) {
            kept = true;
          } else {
            _removeIn(copy, inner);
          }
        }
        return kept;
      }
      final values = at.values;
      if (at.isOpenMap && values != null) {
        var kept = false;
        for (final key in held.asMap().keys) {
          final inner = keyedPath(path, key);
          if (_prune(copy, inner, values)) {
            kept = true;
          } else {
            _removeIn(copy, inner);
          }
        }
        return kept;
      }
      return false;
    }
    final items = at.items;
    if (held.tag == guatiao.Tag.list &&
        items != null &&
        (items.hasMembers || items.variantTag != null)) {
      // An entry keeps its place, emptied, so the ones after it do too.
      var kept = false;
      for (var entry = 0; entry < held.asList().length; entry++) {
        if (_prune(copy, entryPath(path, entry), items)) kept = true;
      }
      return kept;
    }
    return false;
  }

  /// Whether nothing at, above or under [path] was written since the
  /// start.
  bool _untouched(String path) => !_touched.any(
    (written) => isAtOrUnder(path, written) || isAtOrUnder(written, path),
  );

  /// Notes that [path] is written, keeping what a secret held before its
  /// first change for [keepSecret].
  void _touch(String path) {
    if (!_original.containsKey(path) && _isSecret(path)) {
      _original[path] = copyOf(path);
      _originalStamps[path] = _stamp(path);
    }
    _touched.add(path);
  }

  /// Whether the field at [path] is a secret, by its schema or by its
  /// form ([FieldHints.masks]).
  bool _isSecret(String path) {
    if (_held.contains(path) || field(path)?.sensitive == true) return true;
    // A variant's field has its hints with the variant's owner, as
    // `owner.member`.
    final keys = <String>[];
    var owner = path;
    do {
      final last = parsePath(owner).last;
      if (last is! KeyStep) return false;
      keys.insert(0, last.key);
      owner = ownerPath(owner);
    } while (owner.isNotEmpty &&
        field(owner)?.variantTag != null &&
        !_isEntry(owner));
    final key = keys.skip(1).fold(keys.first, memberPath);
    return hints(owner, key).masks;
  }

  /// Moves what the model keeps for entries of the list at [path] from
  /// each old position in [newOf] to its new one.
  void _renumber(String path, Map<int, int> newOf) {
    String? moved(String key) {
      final prefix = '$path[';
      if (!key.startsWith(prefix)) return null;
      final close = key.indexOf(']', prefix.length);
      if (close < 0) return null;
      final old = int.tryParse(key.substring(prefix.length, close));
      final rest = key.substring(close + 1);
      if (old == null ||
          (rest.isNotEmpty && !rest.startsWith('.') && !rest.startsWith('['))) {
        return null;
      }
      final now = newOf[old];
      return now == null || now == old ? null : '$prefix$now]$rest';
    }

    _remapMap(_drafts, moved);
    _remapMap(_issues, moved);
    _remapMap(_ids, moved);
    for (final box in _addBoxes) {
      box.path = moved(box.path) ?? box.path;
    }
    _remapMap(_original, moved);
    _remapMap(_originalStamps, moved);
    _remapMap(_secretWrites, moved);
    _remapSet(_touched, moved);
    _remapSet(_cleared, moved);
    _remapSet(_held, moved);
    _remapSet(_spent, moved);
    // Parts, compiled and kept, go with their entries.
    _remapMap(_parts, moved);
    _remapMap(_compiled, moved);
    _remapMap(_kept, moved);
    _remapMap(_ordinary, moved);
    for (final byId in _kept.values) {
      for (final stash in byId.values) {
        stash.remap(moved);
      }
    }
    _dropCachesWhere((key) => isAtOrUnder(key, path) && key != path);
  }

  /// Forgets what the secrets at and under [path] held before they were
  /// changed or cleared.
  void _forgetOriginals(String path) {
    for (final key in _original.keys.toList()) {
      if (isAtOrUnder(key, path)) _original.remove(key)?.close();
    }
    _originalStamps.removeWhere((key, _) => isAtOrUnder(key, path));
    _cleared.removeWhere((key) => isAtOrUnder(key, path));
  }

  /// Forgets all the model keeps for an entry at [path] that is gone.
  void _dropEntry(String path) {
    _forgetUnder(path);
    _forgetOriginals(path);
    _unwrote(path);
    _touched.removeWhere((key) => isAtOrUnder(key, path));
    _held.removeWhere((key) => isAtOrUnder(key, path));
    _spent.removeWhere((key) => isAtOrUnder(key, path));
    _dropPartsWhere((key) => isAtOrUnder(key, path));
    _dropCachesWhere((key) => isAtOrUnder(key, path));
  }

  /// Forgets the parts of the fields [where] answers for, releasing what
  /// they compiled and kept.
  void _dropPartsWhere(bool Function(String place) where) {
    _parts.removeWhere((key, _) => where(key));
    _ordinary.removeWhere((key, _) => where(key));
    for (final key in _compiled.keys.toList()) {
      if (!where(key)) continue;
      for (final compiled in _compiled.remove(key)!.values) {
        compiled.scope.close();
      }
    }
    for (final key in _kept.keys.toList()) {
      if (!where(key)) continue;
      for (final stash in _kept.remove(key)!.values) {
        stash.close();
      }
    }
  }

  /// [_dropPartsWhere] for the fields under [path], whose values are
  /// replaced or gone: what comes next at their paths is not theirs.
  void _dropPartsUnder(String path) =>
      _dropPartsWhere((key) => key != path && isAtOrUnder(key, path));

  /// The longest path [reason] names, for showing a refusal where it is: a
  /// field's, that of an entry a list or a map holds now, or that of a field
  /// in such an entry. An index or a key that nothing holds leaves the longest
  /// path that there is, such as the list's or the map's.
  String? fieldNamedIn(String reason) {
    final paths = <String>[];
    late final void Function(String, FieldSchema) walk;

    void entries(String path, FieldSchema at) {
      // The record is no entry's owner, and a closed model holds none.
      if (path.isEmpty || _closed) return;
      // A ready part drawn as the field's value says what its entries are;
      // one that is not ready leaves them unread.
      final state = _parts[path];
      final drawn = state?.answer == null || state!.beside
          ? at
          : state.compiled?.schema;
      if (drawn == null) return;
      void entry(String here, FieldSchema? schema) {
        paths.add(here);
        if (schema != null) walk(here, schema);
      }

      if (drawn.isList || drawn.arms.any((arm) => arm.isList)) {
        // A one-or-many field's single value is at the field's own path.
        if (_at(path)?.tag != guatiao.Tag.list) return;
        for (var position = 0; position < lengthOf(path); position++) {
          entry(entryPath(path, position), entriesOf(drawn));
        }
      } else if (drawn.isOpenMap) {
        for (final key in mapKeys(path)) {
          entry(keyedPath(path, key), drawn.values);
        }
      }
    }

    walk = (path, at) {
      entries(path, at);
      if (at.node['properties'] is! Map) {
        final arm = at.memberArm;
        if (arm != null) walk(path, arm);
        final chosen = at.variantTag == null || _closed
            ? null
            : at.variantArm(variantName(path, at));
        for (final variant in at.variantArms) {
          for (final key in variant.memberKeys) {
            final here = memberPath(path, key);
            paths.add(here);
            // A name the chosen arm declares holds what that arm says.
            if (variant.name != chosen?.name &&
                chosen?.schema.member(key) != null) {
              continue;
            }
            walk(here, variant.schema.member(key)!);
          }
        }
        return;
      }
      for (final key in at.memberKeys) {
        final here = memberPath(path, key);
        paths.add(here);
        walk(here, at.member(key)!);
      }
    };

    walk('', schema);
    for (final MapEntry(key: place, value: state) in _parts.entries) {
      final compiled = state.compiled;
      if (compiled == null) continue;
      if (!state.beside) {
        walk(place, compiled.schema);
        continue;
      }
      final holder = ownerPath(place);
      for (final key in compiled.schema.memberKeys) {
        final here = memberPath(holder, key);
        paths.add(here);
        walk(here, compiled.schema.member(key)!);
      }
    }
    paths.sort((a, b) => b.length.compareTo(a.length));
    // What is written in the brackets of a path is an index or a key, and
    // names no field.
    final keys = <(int, int)>[
      if (reason.contains('['))
        for (final path in paths)
          for (final at in _namings(reason, path))
            ..._bracketsFrom(reason, at + path.length),
    ];
    bool inKey(int at) => keys.any((key) => at >= key.$1 && at <= key.$2);
    for (final path in paths) {
      if (_namings(reason, path).any((at) => !inKey(at))) return path;
    }
    return null;
  }

  static final _inName = RegExp(r'[A-Za-z0-9_]');
  static final _segment = RegExp(r'[^.\[\]\s]+');

  /// Where [reason] writes [path] whole: neither the end of a longer name or
  /// path nor the beginning of a longer name.
  static Iterable<int> _namings(String reason, String path) sync* {
    for (
      var at = reason.indexOf(path);
      at >= 0;
      at = reason.indexOf(path, at + 1)
    ) {
      final end = at + path.length;
      if (at > 0 &&
          (reason[at - 1] == '.' || _inName.hasMatch(reason[at - 1]))) {
        continue;
      }
      if (end < reason.length && _inName.hasMatch(reason[end])) continue;
      yield at;
    }
  }

  /// The brackets of the path [reason] goes on to write from [at], each from
  /// where it opens to where it closes.
  static Iterable<(int, int)> _bracketsFrom(String reason, int at) sync* {
    var next = at;
    while (next < reason.length) {
      if (reason[next] == '[') {
        final close = closingBracket(reason, next);
        if (close < 0) return;
        yield (next, close);
        next = close + 1;
      } else if (reason[next] == '.') {
        final member = _segment.matchAsPrefix(reason, next + 1);
        if (member == null) return;
        next = member.end;
      } else {
        return;
      }
    }
  }

  /// Releases the value and the schemas and forms held for it. The
  /// model is unusable afterwards.
  void close() {
    if (_closed) return;
    _closed = true;
    discardPendingEntries();
    _addBoxes.clear();
    tree.close();
    _scope.close();
    for (final known in _scopes.values) {
      known.scope.close();
    }
    for (final schemas in _oneOrManySchemas.values) {
      schemas.close();
    }
    _oneOrManySchemas.clear();
    for (final held in _fieldSchemas.values) {
      held.value.close();
    }
    _fieldSchemas.clear();
    for (final original in _original.values) {
      original?.close();
    }
    _original.clear();
    _originalStamps.clear();
    for (final byId in _compiled.values) {
      for (final compiled in byId.values) {
        compiled.scope.close();
      }
    }
    _compiled.clear();
    for (final byId in _kept.values) {
      for (final stash in byId.values) {
        stash.close();
      }
    }
    _kept.clear();
    _parts.clear();
  }

  @override
  void dispose() {
    close();
    super.dispose();
  }
}

/// The text of one add box. The model holds it, so that closing or removing
/// what the box is drawn in loses nothing.
class _AddText extends TextEditingController {
  _AddText(this.path);

  String path;

  /// Why the text was last refused.
  final refused = ValueNotifier<Worded?>(null);

  /// Adds [text] as the box does, answering why it was refused. The box
  /// drawn last gave it, and it is called once that box is gone too.
  Worded? Function(String path, String text)? take;

  /// How many boxes draw it now.
  var boxes = 0;
  var taking = false;

  _AddText copy() => _AddText(path)
    ..value = value
    ..refused.value = refused.value
    ..take = take;

  // The text may be a secret.
  @override
  String toString() => 'TextEditingController';

  @override
  void dispose() {
    refused.dispose();
    super.dispose();
  }
}

/// The text of the add box at [path] of [model], for a box that draws it
/// until [closeAddBox].
TextEditingController openAddBox(FormModel model, String path) {
  for (final box in model._addBoxes) {
    if (box.path == path) return box..boxes += 1;
  }
  final box = _AddText(path)..boxes = 1;
  if (!model._closed) model._addBoxes.add(box);
  return box;
}

/// A box no longer draws [box]; text left in it stays pending in [model].
void closeAddBox(FormModel model, TextEditingController box) {
  box as _AddText;
  if (--box.boxes > 0) return;
  if (box.text.isEmpty || !model._addBoxes.contains(box)) {
    model._dropAddBox(box);
  }
}

/// Whether [box] is still the one [model] keeps for [path].
bool isAddBoxOf(FormModel model, TextEditingController box, String path) =>
    (box as _AddText).path == path &&
    (model._closed || model._addBoxes.contains(box));

/// Whether an add box of [model] at [path] shows a refusal of its own.
bool hasRefusedAddBox(FormModel model, String path) =>
    model._addBoxes.any((box) => box.path == path && box.refused.value != null);

ValueListenable<Worded?> addBoxRefusal(TextEditingController box) =>
    (box as _AddText).refused;

/// The person changed the text of [box].
void editedAddBox(TextEditingController box) =>
    (box as _AddText).refused.value = null;

/// How the box drawing [box] adds what is typed.
void drawnAddBox(
  TextEditingController box,
  Worded? Function(String path, String text) take,
) => (box as _AddText).take = take;

/// What [add] answers, and the path of the entry it added to [model], or
/// `null` where it added none.
(T, String?) addedBy<T>(FormModel model, T Function() add) {
  model._added = null;
  final answer = add();
  return (answer, model._added);
}

/// [said], which an add to [model] answered, as it is kept: the model's own
/// refusal when it says the same, which each reader says anew, else [said].
Worded wordedRefusal(FormModel model, String said) {
  final own = model._answered;
  return own != null && own(model.words) == said ? own : (_) => said;
}

/// Adds the text of [box], clearing it, or answers why it was refused.
String? takeAddBox(FormModel model, TextEditingController box) {
  box as _AddText;
  final text = box.text.trim();
  final take = box.take;
  if (text.isEmpty || box.taking || take == null) return null;
  final Worded? refused;
  box.taking = true;
  model._answered = null;
  try {
    refused = take(box.path, text);
  } finally {
    box.taking = false;
  }
  if (refused == null) {
    model._clearAddBox(box);
  } else {
    box.refused.value = refused;
  }
  model._answered = null;
  return refused?.call(model.words);
}

/// Every control a view of [model] draws that says a problem of its own, in a
/// part closed or not, by path, with its schema: the fields shown and the
/// entries of a map of values.
Map<String, FieldSchema> fieldsDrawn(FormModel model) {
  final found = <String, FieldSchema>{};
  for (final visit in model._walk(asDrawn: true)) {
    if (!visit.drawn) continue;
    final path = visit.path;
    final schema = visit.schema;
    found[path] = schema;
    final values = schema.values;
    if (visit.part?.answer != null ||
        !schema.isOpenMap ||
        schema.isList ||
        schema.isBytes ||
        schema.memberArm != null ||
        schema.oneOrManyArm != null ||
        (values != null && (values.hasMembers || values.variantTag != null)) ||
        model._heldNow(path)) {
      continue;
    }
    for (final key in model.mapKeys(path)) {
      found[keyedPath(path, key)] = values ?? FieldSchema(const {});
    }
  }
  return found;
}

/// The judgement of [given] for [model], one for every view and caller.
Judgement judgementOf(FormModel model, Map<String, String> given) =>
    model._judgementOf(given);

/// The field of [model] a view draws at [path], with where its hints and
/// visibility are asked, or `null`.
({
  FieldSchema schema,
  FieldSchema scopeSchema,
  String scopePath,
  String relative,
  bool required,
  bool entry,
})?
fieldAt(FormModel model, String path) {
  for (final visit in model._walk(asDrawn: true)) {
    if (visit.path != path) continue;
    if (!visit.drawn) return null;
    return (
      schema: visit.schema,
      scopeSchema: visit.scopeSchema,
      scopePath: visit.scopePath,
      relative: visit.relative,
      required: visit.required,
      entry: visit.entry,
    );
  }
  return null;
}

/// Whether [model] was closed, and has nothing left to read.

/// Whether the entry of variants at [path] of [model], of [schema], must
/// hold an arm.
bool entryRequiredAt(FormModel model, String path, FieldSchema schema) =>
    model._entryRequired(path, schema);

/// What the entries of a list field are: a list's own, or those of the list
/// arm of a union.
FieldSchema? entriesOf(FieldSchema schema) {
  if (schema.items case final items?) return items;
  for (final arm in schema.arms) {
    if (arm.isList) return arm.items;
  }
  return null;
}

/// A field as [fieldAt] answers it.
typedef _FieldAt = ({
  FieldSchema schema,
  FieldSchema scopeSchema,
  String scopePath,
  String relative,
  bool required,
  bool entry,
});

/// What a view of the one path [at] draws there, one of the three, or `null`
/// where nothing stands: the members of a group or of an entry of a list or a
/// map of groups; a field by its own control, an entry of variants among
/// them; the box of an entry of a map of values.
({FieldSchema? members, _FieldAt? field, FieldSchema? value})? shapeAt(
  FormModel model,
  String at,
) {
  // A host's hold is shown where it is, and nothing under it.
  for (var up = ownerPath(at); up.isNotEmpty; up = ownerPath(up)) {
    if (isHeldWhole(model, up)) return null;
  }
  final field = fieldAt(model, at);
  if (field != null) {
    final schema = field.schema;
    final group =
        schema.hasMembers &&
        partAt(model, at) == null &&
        !isHeldWhole(model, at) &&
        !isHeldCleared(model, at);
    return group
        ? (members: schema, field: null, value: null)
        : (members: null, field: field, value: null);
  }
  if (at.isEmpty || !drawsAt(model, at)) return null;
  final owner = fieldAt(model, ownerPath(at))?.schema;
  if (owner == null) return null;
  if (owner.isOpenMap) {
    final values = owner.values ?? FieldSchema(const {});
    return values.hasMembers
        ? (members: values, field: null, value: null)
        : (members: null, field: null, value: values);
  }
  final items = entriesOf(owner);
  return items != null && items.hasMembers
      ? (members: items, field: null, value: null)
      : null;
}

/// Whether a view of [model] draws something at [path], in a part closed or
/// not: a field shown, or an entry of a list or a map.
bool drawsAt(FormModel model, String path) {
  final shown = <String, _Visit>{
    for (final visit in model._walk(asDrawn: true))
      if (visit.drawn) visit.path: visit,
  };
  bool entry(String at) {
    final owner = ownerPath(at);
    final schema = shown[owner]?.schema;
    if (schema == null || model._heldNow(owner)) return false;
    if (schema.isOpenMap) {
      return model.mapKeys(owner).any((key) => keyedPath(owner, key) == at);
    }
    if (!schema.isList &&
        schema.oneOrManyArm == null &&
        !schema.arms.any((arm) => arm.isList)) {
      return false;
    }
    for (var position = 0; position < model.lengthOf(owner); position++) {
      if (entryPath(owner, position) == at) return true;
    }
    return false;
  }

  try {
    for (var at = path; at.isNotEmpty; at = ownerPath(at)) {
      if (!shown.containsKey(at) && !entry(at)) return false;
    }
  } on FormatException {
    return false;
  }
  return path.isNotEmpty;
}

/// What a `PickPath` is asked for.
enum PathKind {
  /// A file that is there (`widget: file`).
  file,

  /// A file to be made, chosen as one is saved (`widget: new_file`).
  newFile,

  /// A folder (`widget: folder`).
  folder,
}

/// One field as the form draws it, for an app's `FieldBuilder`,
/// `FieldFrame`, `ChoicesFor` and [PartFor]: what it is, how it is shown
/// now, and its value, read and set through the model.
///
/// A slot [PartFor] is given is the model's own: its [problem] is the
/// model's issue, it has no [note], and it is [enabled] unless `readOnly`.
///
/// The slot of a secret, or of a field with one in it, says whether
/// anything is held ([isHeld]) and gives no value: [value] and [text] are
/// `null`.
class FormFieldSlot {
  FormFieldSlot._({
    required this.model,
    required this.path,
    required this.schema,
    required this.hints,
    required this.required,
    required this.enabled,
    required this.title,
    required this.help,
    required this.problem,
    required this.note,
    required this.sensitive,
    this.toggle,
  });

  final FormModel model;

  /// The field's path, in guatiao_intake's grammar.
  final String path;
  final FieldSchema schema;

  /// [FormModel.placeOf] its path: a name to compare and key by, no path.
  String get place => model.placeOf(path);

  /// The path of what holds it: `''` for a member of the record.
  String get ownerPath => paths.ownerPath(path);

  /// The form's hints for it: `widget`, `placeholder`, `unit`.
  final FieldHints hints;
  final bool required;

  /// Whether a person may change it now.
  final bool enabled;

  /// What it is called and how it is explained: the app's words for it
  /// ([FormWords.textOf]), else its schema's.
  final String title;
  final String help;

  /// What is wrong with it (the host's problem, else the model's issue),
  /// and the app's note on it; `null` when there is none.
  final String? problem;
  final String? note;

  /// Whether it is a secret or holds one, by its schema or its form.
  final bool sensitive;

  /// Turns a yes-or-no field over, as a press on its switch does; `null`
  /// for any other field and while a person may not. For the label a frame
  /// draws beside the switch, which people expect to answer a press too.
  final void Function()? toggle;

  /// The `format` it names, or its entries' for a list.
  String? get format =>
      schema.format ??
      schema.items?.format ??
      schema.oneOrManyArm?.items?.format;

  /// The form's `widget` for it.
  String? get widget => hints.widget;

  /// The kind of path its box offers to choose, by its [widget]: `null` for
  /// a secret, a `readOnly` field and any field the form draws as other than
  /// a one-line text box (a list, one with choices or suggestions). Choices
  /// an app gives (`choicesFor`) are the view's: the model does not know them.
  PathKind? get pathKind {
    final kind = switch (widget) {
      'file' => PathKind.file,
      'new_file' => PathKind.newFile,
      'folder' => PathKind.folder,
      _ => null,
    };
    return kind == null || sensitive || schema.readOnly || !_boxed
        ? null
        : kind;
  }

  /// Whether the form draws it as a text box, by its schema and its part.
  bool get _boxed =>
      model._parts[path]?.answer == null &&
      !schema.isBytes &&
      !schema.isBool &&
      !schema.isList &&
      !schema.isObject &&
      !schema.hasMembers &&
      schema.variantTag == null &&
      schema.memberArm == null &&
      schema.oneOrManyArm == null &&
      (schema.numberArm == null || schema.wordArm == null) &&
      !schema.arms.any((arm) => arm.isList) &&
      schema.choices == null &&
      schema.suggestions == null;

  /// Whether anything is held or typed there.
  bool get isHeld => model.holds(path);

  /// What it holds as plain Dart, `guatiao.absent` when nothing; `null`
  /// when it is [sensitive].
  Object? get value => sensitive ? null : model.read(path);

  /// What its text box shows; `null` when it is [sensitive].
  String? get text => sensitive ? null : model.text(path);

  /// Sets it to [value], as [FormModel.setValue] does.
  void setValue(Object? value) => model.setValue(path, value);

  /// Sets it from [text], read as its kind, as [FormModel.setText] does.
  void setText(String? text) => model.setText(path, text, at: schema);

  /// Clears it.
  void remove() => model.remove(path);

  /// The object the field is a member of (an entry's list or map), as it
  /// stands now: a read-only view of the value, not a copy, a secret
  /// beside the field included; `null` when nothing holds it yet.
  guatiao.Ref? get holder {
    final owner = ownerPath;
    return owner.isEmpty ? root : intake.at(model.tree, owner);
  }

  /// The whole record as it stands now, a read-only view of the value, its
  /// secrets included.
  guatiao.Ref get root {
    final tree = model.tree;
    return guatiao.Ref.borrowedFrom(tree, tree.requireNode);
  }

  @override
  String toString() => 'FormFieldSlot($path)';
}

/// A [FormFieldSlot], for the view.
FormFieldSlot formFieldSlot({
  required FormModel model,
  required String path,
  required FieldSchema schema,
  required FieldHints hints,
  required bool required,
  required bool enabled,
  required String title,
  required String help,
  required String? problem,
  required String? note,
  required bool sensitive,
  void Function()? toggle,
}) => FormFieldSlot._(
  model: model,
  path: path,
  schema: schema,
  hints: hints,
  required: required,
  enabled: enabled,
  title: title,
  help: help,
  problem: problem,
  note: note,
  sensitive: sensitive,
  toggle: toggle,
);

/// Whether a titled control needs a value, or more entries when given [count].
bool needsFormInput(
  FormModel model,
  String path,
  FieldSchema schema, {
  required bool required,
  int? count,
}) {
  final needsValue = model._needsValue(path, required, schema);
  if (count == null) return needsValue;
  final least = schema.isOpenMap ? 'minProperties' : 'minItems';
  final tooFew = switch ((schema.oneOrManyArm ?? schema).node[least]) {
    final num minimum => count < minimum,
    final BigInt minimum => BigInt.from(count) < minimum,
    _ => false,
  };
  return tooFew && (model.holds(path) || needsValue);
}

/// The member [key] of what [model] holds at [path], whose schema is [at]:
/// its schema, whether it must hold a value (required, and not written as
/// `null` while it holds nothing), and the id of the part beside a field it
/// belongs to. For the view.
({FieldSchema schema, bool required, String? partId})? memberAt(
  FormModel model,
  String path,
  FieldSchema at,
  String key,
) {
  final found = model._memberOf(path, at, key);
  if (found == null) return null;
  final required = model._mustHold(
    memberPath(path, key),
    found.required,
    found.node,
    found.schema,
  );
  return (schema: found.schema, required: required, partId: found.partId);
}

/// The first arm of the variant [at] that declares [key] as [arm] does: a
/// control is kept from one arm to another only where both declare it alike.
int firstDeclaring(FieldSchema at, VariantArm arm, String key) {
  final own = arm.schema.member(key)!.node;
  return at.variantArms.indexWhere((other) {
    final member = other.schema.member(key);
    return member != null && _same(member.node, own);
  });
}

/// Whether the field [key] of [arm], the chosen arm of the variant at
/// [path], must hold a value, as [memberAt] says of a member.
bool armRequiredAt(FormModel model, String path, VariantArm arm, String key) =>
    model._mustHold(
      memberPath(path, key),
      arm.schema.requiredKeys.contains(key),
      model._nodeOf((arm.schema.node['properties'] as Map)[key] as Map),
      arm.schema.member(key)!,
    );

/// The part the field at [path] of [model] has, and its schema while it
/// is ready; `null` for an ordinary field. For the view.
({FormPart answer, FieldSchema? schema})? partAt(FormModel model, String path) {
  final state = model._parts[path];
  final answer = state?.answer;
  if (answer == null) return null;
  return (answer: answer, schema: state!.compiled?.schema);
}

/// Runs [hear], a box telling [model] what was typed, and calls [heard] at
/// the first change it makes, before the listeners: what they set in answer
/// is not what was typed.
void hearTyping(FormModel model, void Function() heard, void Function() hear) {
  model._heard = heard;
  try {
    hear();
  } finally {
    model._heard = null;
  }
}

/// Whether a host holds a value at or under [path] that [model] may not
/// show (`held`); for the view, which draws such a field as a secret.
bool isHeldPath(FormModel model, String path) =>
    model._held.any((held) => isAtOrUnder(held, path));

/// [FormModel.layout] in [words].
List<FormGroup> layoutIn(
  FormModel model,
  FormWords words,
  String path,
  FieldSchema? at,
) => model._layout(words, path, at);

/// [FormModel.issues] in [words].
Map<String, String> issuesIn(FormModel model, FormWords words) =>
    Map.unmodifiable({
      for (final MapEntry(:key, :value) in model._issues.entries)
        key: value(words),
    });

/// What the field at [path], a member, is called: the app's title for it,
/// else its schema's, else its property's name written for a person.
String nameOfField(
  FormModel model,
  String path,
  FieldSchema schema,
  FormWords words,
) {
  final said = words.textOf(path, model.fieldPath(path), schema);
  if (said?.title case final title?) return title;
  if (schema.title.isNotEmpty) return schema.title;
  // An entry of variants is its choice, which its tag names.
  if (schema.variantTag case final tag? when model._isEntry(path)) {
    return _written(tag);
  }
  return switch (parsePath(path).last) {
    KeyStep(:final key) => _written(key),
    PositionStep() => '',
  };
}

/// Between the words of a property's name: at `_`, `-` and spaces, and where
/// a capital starts a word (`lendSeconds`, `HTTPServer`).
final _wordBreak = RegExp(
  r'[_\-\s]+|(?<=[\p{Ll}\p{N}])(?=\p{Lu})|(?<=\p{Lu})(?=\p{Lu}\p{Ll}{2})',
  unicode: true,
);
final _lowerCase = RegExp(r'\p{Ll}', unicode: true);
final _upperCase = RegExp(r'\p{Lu}', unicode: true);

/// [name] as a person writes it: `lend_seconds` and `lendSeconds` as
/// `Lend seconds`. An initialism keeps its capitals (`serverURL`, `userIDs`).
String _written(String name) {
  final text = [
    for (final word in name.split(_wordBreak))
      if (word.isNotEmpty)
        !word.contains(_lowerCase) || _upperCase.allMatches(word).length > 1
            ? word
            : word.toLowerCase(),
  ].join(' ');
  // A name of separators alone is shown as it is.
  if (text.isEmpty) return name;
  final first = String.fromCharCode(text.runes.first);
  return '${first.toUpperCase()}${text.substring(first.length)}';
}

/// [nameOfField], marked while the field is deprecated: what stands over its
/// control.
String titleOfField(
  FormModel model,
  String path,
  FieldSchema schema,
  FormWords words,
) {
  final name = nameOfField(model, path, schema, words);
  return schema.deprecated ? words.deprecatedTitle(name) : name;
}

/// [issuesIn] at [path] alone.
String? issueAt(FormModel model, String path, FormWords words) =>
    model._issues[path]?.call(words);

/// Whether what is typed at [path] waits for the same typed once more.
bool isUnrepeated(FormModel model, String path) =>
    model._issues[path] == FormModel._notRepeated;

/// Whether [model] has an issue at [path] or under it.
bool hasIssueIn(FormModel model, String path) =>
    model._issues.keys.any((key) => isAtOrUnder(key, path));

/// Whether a host holds the whole field at [path]: now, and nothing was
/// written over it.
bool isHeldWhole(FormModel model, String path) => model._heldNow(path);

/// Whether the field at [path], whose schema is [field], holds something
/// other than its default. Of a secret it asks only whether it is held.
bool isSetAt(FormModel model, String path, FieldSchema field) =>
    model._drafts.keys.any((draft) => isAtOrUnder(draft, path)) ||
    model._held.any(
      (held) => isAtOrUnder(held, path) && model._heldNow(held),
    ) ||
    _isSet(model._at(path), field);

bool _isSet(guatiao.Ref? held, FieldSchema? field) {
  if (held == null) return false;
  switch (held.tag) {
    case guatiao.Tag.absent:
    case guatiao.Tag.nullValue:
      return false;
    case guatiao.Tag.map when field != null && field.hasMembers:
      final members = held.asMap();
      return members.keys.any((key) => _isSet(members[key], field.member(key)));
    case guatiao.Tag.map when held.asMap().keys.isEmpty:
    case guatiao.Tag.list when held.asList().length == 0:
      return false;
    default:
      // A key no field declares is not drawn, so it opens nothing.
      if (field == null) return false;
      return !field.hasDefault ||
          FormModel._hasSecret(field.node) ||
          !_same(held.toDart(), field.defaultValue);
  }
}

bool _same(Object? one, Object? other) => switch ((one, other)) {
  (final List<Object?> one, final List<Object?> other) =>
    one.length == other.length &&
        Iterable<int>.generate(one.length)
            .every((at) => _same(one[at], other[at])),
  (final Map<Object?, Object?> one, final Map<Object?, Object?> other) =>
    one.length == other.length &&
        one.keys.every(
          (key) => other.containsKey(key) && _same(one[key], other[key]),
        ),
  _ => one == other,
};

/// Whether a host held the whole field at [path] and a person cleared it.
bool isHeldCleared(FormModel model, String path) =>
    model._held.contains(path) && model._cleared.contains(path);

/// The list or map [path] is an entry of, or [path] itself when it ends in
/// a member.
String _ownerOfEntry(String path) {
  if (!path.endsWith(']')) return path;
  var quoted = false;
  var open = -1;
  for (var at = 0; at < path.length; at++) {
    final character = path[at];
    if (quoted) {
      if (character == r'\') {
        at += 1;
      } else if (character == '"') {
        quoted = false;
      }
    } else if (character == '[') {
      open = at;
      quoted = at + 1 < path.length && path[at + 1] == '"';
      if (quoted) at += 1;
    }
  }
  return open > 0 ? path.substring(0, open) : path;
}

/// A schema and a form held as guatiao values.
class _Scope {
  _Scope._(this.schemaJson, this.formJson, this.schema, this.form);

  factory _Scope(
    Map<String, Object?> described,
    Map<String, Object?> formJson,
  ) {
    final schemaJson = _secretThrough(described);
    final schema = guatiao.Value.fromDart(schemaJson);
    try {
      return _Scope._(
        schemaJson,
        formJson,
        schema,
        guatiao.Value.fromDart(formJson),
      );
    } catch (_) {
      schema.close();
      rethrow;
    }
  }

  /// [written] with its references followed, and [formJson] laid over the
  /// form guatiao_intake implies for it, or that form alone.
  factory _Scope.of(
    Map<String, Object?> written,
    Map<String, Object?>? formJson,
  ) {
    final schemaJson = inlineRefs(written);
    final schema = guatiao.Value.fromDart(schemaJson);
    try {
      final shown = intake.providerForm(
        schema,
        formJson == null ? null : {intake.providerFormKey: formJson},
      )!;
      try {
        return _Scope(
          schemaJson,
          (shown.toDart() as Map).cast<String, Object?>(),
        );
      } finally {
        shown.close();
      }
    } finally {
      schema.close();
    }
  }

  /// The schema, what is in a secret group marked as one itself.
  final Map<String, Object?> schemaJson;
  final Map<String, Object?> formJson;
  final guatiao.Value schema;
  final guatiao.Value form;

  /// Whether a node of the schema takes `null`, once asked.
  final takesNull = Expando<bool>();

  void close() {
    schema.close();
    form.close();
  }
}

/// The part a field has: whose it is, the answer, and its compiled schema
/// while it is ready.
class _PartState {
  _PartState(this.id, this.answer);

  String? id;
  FormPart? answer;

  /// The round of asking it last switched in.
  int switchedIn = -1;
  _Compiled? compiled;

  /// Whether its members stand beside the field.
  bool get beside => answer?.beside ?? false;
}

/// [node] with the mark of a secret group on everything in it, since a
/// field is drawn and kept by its own schema alone. A schema with no
/// secret is answered as it is.
Map<String, Object?> _secretThrough(
  Map<String, Object?> node, [
  bool within = false,
]) {
  if (!within && !FormModel._hasSecret(node)) return node;
  final secret =
      within || node['x-sensitive'] == true || node['writeOnly'] == true;
  Object? under(Object? schema) => schema is Map
      ? _secretThrough(schema.cast<String, Object?>(), secret)
      : schema;
  return {
    for (final MapEntry(:key, :value) in node.entries)
      key: switch (key) {
        'properties' when value is Map => {
          for (final MapEntry(:key, :value) in value.entries)
            '$key': under(value),
        },
        'items' || 'additionalProperties' => under(value),
        'prefixItems' ||
        'anyOf' ||
        'oneOf' ||
        'allOf' when value is List => [for (final each in value) under(each)],
        _ => value,
      },
    if (secret) 'x-sensitive': true,
  };
}

/// A ready part's schema and form, compiled once per place and id.
class _Compiled {
  _Compiled(this.scope) : schema = FieldSchema(scope.schemaJson);

  final _Scope scope;
  final FieldSchema schema;

  /// Whether its held paths were taken in.
  bool heldGiven = false;

  /// Its members as its form lays them out, once asked.
  List<String>? order;
}

/// What a part not chosen holds: its values, in the wiping allocator, and
/// what the model keeps for their paths.
class _Stash {
  final values = <String, guatiao.Value>{};
  final drafts = <String, String>{};
  final issues = <String, Worded>{};
  final ids = <String, List<int>>{};
  final original = <String, guatiao.Value?>{};
  final originalStamps = <String, int>{};
  final written = <String, int>{};
  final parts = <String, _PartState>{};
  final kept = <String, Map<String?, _Stash>>{};
  final ordinary = <String, int>{};
  final touched = <String>{};
  final cleared = <String>{};
  final held = <String>{};
  final spent = <String>{};
  final boxes = <_AddText>[];

  bool get isEmpty =>
      boxes.isEmpty &&
      values.isEmpty &&
      drafts.isEmpty &&
      original.isEmpty &&
      kept.isEmpty &&
      held.isEmpty;

  /// The native values it holds, at any depth.
  Iterable<guatiao.Value> get memory sync* {
    yield* values.values;
    for (final value in original.values) {
      if (value != null) yield value;
    }
    for (final byId in kept.values) {
      for (final stash in byId.values) {
        yield* stash.memory;
      }
    }
  }

  /// Moves every path it keeps as [moved] says (`null`: it stays).
  void remap(String? Function(String path) moved) {
    _remapMap(values, moved);
    _remapMap(drafts, moved);
    _remapMap(issues, moved);
    _remapMap(ids, moved);
    _remapMap(original, moved);
    _remapMap(originalStamps, moved);
    _remapMap(written, moved);
    _remapMap(parts, moved);
    _remapMap(kept, moved);
    _remapMap(ordinary, moved);
    _remapSet(touched, moved);
    _remapSet(spent, moved);
    _remapSet(cleared, moved);
    _remapSet(held, moved);
    for (final box in boxes) {
      box.path = moved(box.path) ?? box.path;
    }
    for (final byId in kept.values) {
      for (final stash in byId.values) {
        stash.remap(moved);
      }
    }
  }

  void close() {
    for (final value in memory.toList()) {
      value.close();
    }
    _disposeBoxes();
  }

  void _disposeBoxes() {
    for (final box in boxes) {
      box.dispose();
    }
    boxes.clear();
    for (final byId in kept.values) {
      for (final stash in byId.values) {
        stash._disposeBoxes();
      }
    }
  }
}

/// Moves the keys of [table] as [moved] says (`null`: it stays).
void _remapMap<T>(Map<String, T> table, String? Function(String) moved) {
  final out = <String, T>{};
  for (final key in table.keys.toList()) {
    final to = moved(key);
    if (to != null) out[to] = table.remove(key) as T;
  }
  table.addAll(out);
}

/// [_remapMap] for a set.
void _remapSet(Set<String> table, String? Function(String) moved) {
  final out = <String>{};
  for (final key in table.toList()) {
    final to = moved(key);
    if (to != null && table.remove(key)) out.add(to);
  }
  table.addAll(out);
}

/// The field's own schema and its `items` schema held as guatiao values.
class _OneOrManySchemas {
  _OneOrManySchemas._(this.of, this.whole, this.items);

  factory _OneOrManySchemas.from(FieldSchema owner, FieldSchema items) {
    final whole = guatiao.Value.fromDart(owner.node);
    try {
      return _OneOrManySchemas._(
        owner.node,
        whole,
        guatiao.Value.fromDart(items.node),
      );
    } catch (_) {
      whole.close();
      rethrow;
    }
  }

  /// The schema they were made from.
  final Map<String, Object?> of;
  final guatiao.Value whole;
  final guatiao.Value items;

  void close() {
    whole.close();
    items.close();
  }
}

/// A field's schema held as a guatiao value, for checking what it holds.
class _HeldSchema {
  /// [of] as a value; [replaced], the one held for the same path before,
  /// is closed.
  _HeldSchema(this.of, _HeldSchema? replaced)
    : value = guatiao.Value.fromDart(of) {
    replaced?.value.close();
  }

  final Map<String, Object?> of;
  final guatiao.Value value;
}

/// One field as the form draws it, for [FormModel.check] and
/// [FormModel.shownValue].
class _Visit {
  const _Visit({
    required this.path,
    required this.node,
    required this.schema,
    required this.declared,
    required this.root,
    required this.required,
    required this.hidden,
    required this.descends,
    required this.secret,
    required this.scopePath,
    required this.scopeSchema,
    required this.relative,
    required this.depth,
    required this.part,
    required this.entry,
  });

  final String path;

  /// Whether it is an entry of a list or a map of variants, not a field.
  final bool entry;

  /// Its schema as its holder declares it, a part aside.
  final FieldSchema declared;

  /// The schema it is part of, whose `$defs` it finds: the record's or a
  /// part's.
  final Map<String, Object?> root;

  /// What holds it, that one's schema, and its key there: where its hints
  /// and visibility are asked.
  final String scopePath;
  final FieldSchema scopeSchema;
  final String relative;

  /// How many parts it is in.
  final int depth;

  /// The part it has, or `null`.
  final _PartState? part;

  /// Its schema as written, an optional value's `null` arm included.
  final Map<String, Object?> node;
  final FieldSchema schema;
  final bool required;
  final bool hidden;

  /// Whether its members or entries are visited, each on its own.
  final bool descends;
  final bool secret;

  /// Whether a view draws a control for it: shown, and no part ready beside
  /// it stands in its place.
  bool get drawn =>
      !hidden && !(part?.beside == true && part?.compiled != null);
}
