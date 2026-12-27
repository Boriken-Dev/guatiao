// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Every text of a form's schema and of [FormWords] replaced by a marked one:
// nothing else is shown or told to a screen reader. What the value holds is
// digits, so a letter outside a mark is a text no method reached.
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

String _m(String text) => '«$text»';

class Marked extends FormWords {
  Marked(this.paths);

  /// Every `fieldPath` each method was asked with.
  final Set<String> paths;

  String _asked(String path, String fieldPath) {
    paths.add('$path=$fieldPath');
    return fieldPath;
  }

  @override
  FieldText? textOf(String path, String fieldPath, FieldSchema field) {
    final at = _asked(path, fieldPath);
    return FieldText(
      title: _m('title $at'),
      help: _m('help $at'),
      unit: _m('unit'),
      placeholder: _m('placeholder $at'),
      unset: at == 'gone' ? _m('unset') : null,
      mediaType: _m('media'),
    );
  }

  @override
  SectionText? sectionOf(String path, String fieldPath, String id) {
    final at = _asked(path, fieldPath);
    return SectionText(
      title: _m('section $at $id'),
      help: _m('section help $at $id'),
    );
  }

  @override
  ChoiceText? choiceOf(
    String path,
    String fieldPath,
    FieldSchema field,
    Object? value,
  ) {
    final at = _asked(path, fieldPath);
    return ChoiceText(
      label: _m('choice $at $value'),
      detail: _m('detail $at $value'),
    );
  }

  @override
  String? armOf(
    String path,
    String fieldPath,
    FieldSchema field,
    Object? name,
  ) {
    final at = _asked(path, fieldPath);
    return at == 'untitled' ? null : _m('arm $at $name');
  }

  @override
  String get partPending => _m('pending');
  @override
  String requiredTitle(String title) => _m('required $title');
  @override
  String defaultIs(String shown) => _m('default $shown');
  @override
  String deprecatedTitle(String title) => _m('deprecated $title');
  @override
  String get switchedOn => _m('on');
  @override
  String get switchedOff => _m('off');
  @override
  String number(num value) => _m('number $value');
  @override
  String several(List<String> values) => _m(values.join(', '));
  @override
  String get notSet => _m('not set');
  @override
  String get trueChoice => _m('true');
  @override
  String get falseChoice => _m('false');
  @override
  String notOffered(String label) => _m('not offered $label');
  @override
  String get none => _m('none');
  @override
  String get byDefault => _m('by default');
  @override
  String get custom => _m('custom');
  @override
  String get moreSettings => _m('more');
  @override
  String get secretHeld => _m('secret held');
  @override
  String get reveal => _m('reveal');
  @override
  String get conceal => _m('conceal');
  @override
  String get copy => _m('copy');
  @override
  String get clearSecret => _m('clear secret');
  @override
  String get keepSecret => _m('keep secret');
  @override
  String get empty => _m('empty');
  @override
  String get held => _m('held');
  @override
  String bytes(int count) => _m('bytes $count');
  @override
  String get choose => _m('choose');
  @override
  String get save => _m('save');
  @override
  String get clear => _m('clear');
  @override
  String get edit => _m('edit');
  @override
  String get view => _m('view');
  @override
  String get close => _m('close');
  @override
  String entry(String title, int position) => _m('entry $title $position');
  @override
  String addTo(String title) => _m('add to $title');
  @override
  String get add => _m('add');
  @override
  String remove(String what) => _m('remove $what');
  @override
  String removeEntry(int position) => _m('remove entry $position');
  @override
  String moveUp(String what) => _m('up $what');
  @override
  String moveDown(String what) => _m('down $what');
  @override
  String newKey(String title) => _m('new key $title');
  @override
  String valueOf(String key) => _m('value of $key');
  @override
  String get notBoolean => _m('not boolean');
  @override
  String get notWhole => _m('not whole');
  @override
  String get notNumber => _m('not number');
  @override
  String get notBase64 => _m('not base64');
  @override
  String needed(FieldSchema field) => _m('needed');
  @override
  String keyTaken(String key) => _m('taken $key');
  @override
  String get entryRefused => _m('entry refused');
  @override
  String invalid(FieldSchema field, FormRefusal refusal) =>
      _m('invalid ${refusal.keyword}');
}

Map<String, Object?> _word(List<String> values, {Object? byDefault}) => {
  'type': 'string',
  'enum': values,
  'x-enum-labels': {for (final value in values) value: 'Label $value'},
  'default': ?byDefault,
};

final _schema = {
  ...obj({
    'name': {'type': 'string', 'title': 'Name', 'description': 'Who it is'},
    'mode': {
      ..._word(['alpha', 'beta'], byDefault: 'alpha'),
      'title': 'Mode',
      'x-section': 'net',
    },
    'pick': {
      ..._word(['one', 'two']),
      'title': 'Pick',
      'x-section': 'net',
    },
    'gone': {
      ..._word(['alpha']),
      'title': 'Gone',
    },
    'host': {
      'type': 'string',
      'title': 'Host',
      'examples': ['localhost', 'remote'],
      'default': 'localhost',
    },
    'maybe': {'type': 'boolean', 'title': 'Maybe', 'default': true},
    'port': {'type': 'integer', 'title': 'Port', 'maximum': 10, 'default': 5},
    'count': {'type': 'integer', 'title': 'Count', 'default': 4},
    'ratio': {'type': 'number', 'title': 'Ratio'},
    'level': {'type': 'integer', 'title': 'Level', 'minimum': 0, 'maximum': 4},
    'retries': {
      'title': 'Retries',
      'anyOf': [
        {'type': 'integer'},
        {
          ..._word(['never']),
        },
      ],
      'default': 'never',
    },
    'shape': {
      'title': 'Shape',
      'x-variant-tag': 'kind',
      'oneOf': [
        {
          ...obj({
            'kind': {'const': 'tcp'},
            'door': {'type': 'integer', 'title': 'Door'},
          }),
          'title': 'Over TCP',
        },
        {
          ...obj({
            'kind': {'const': 'udp'},
          }),
          'title': 'Over UDP',
        },
      ],
    },
    'union': {
      'title': 'Union',
      'anyOf': [
        _word(['off', 'auto']),
        {
          ...obj({
            'speed': {'type': 'integer', 'title': 'Speed'},
          }),
          'title': 'By hand',
        },
      ],
    },
    'untitled': {
      'title': 'Untitled',
      'anyOf': [
        _word(['off']),
        obj({
          'speed': {'type': 'integer', 'title': 'Speed'},
        }),
      ],
    },
    'modes': {
      'type': 'array',
      'title': 'Modes',
      'items': _word(['fast', 'slow', 'still']),
      'default': ['fast', 'slow'],
    },
    'chosen': {
      'type': 'array',
      'title': 'Chosen',
      'items': _word(['fast', 'slow']),
    },
    'numbers': {
      'type': 'array',
      'title': 'Numbers',
      'items': {'type': 'integer'},
    },
    'single': {
      'title': 'Single',
      'anyOf': [
        _word(['fast', 'slow']),
        {
          'type': 'array',
          'items': _word(['fast', 'slow']),
        },
      ],
    },
    'listed': {
      'title': 'Listed',
      'anyOf': [
        {'type': 'boolean'},
        {
          'type': 'array',
          'items': _word(['fast', 'slow']),
        },
        {'type': 'integer'},
      ],
    },
    'servers': {
      'type': 'array',
      'title': 'Servers',
      'items': obj({
        'alias': {'type': 'string', 'title': 'Alias'},
        'kind': {
          ..._word(['big', 'small']),
          'title': 'Kind',
        },
      }),
    },
    'env': {
      'type': 'object',
      'title': 'Environment',
      'additionalProperties': {'type': 'string'},
    },
    'zones': {
      'type': 'object',
      'title': 'Zones',
      'propertyNames': _word(['east', 'west', 'south']),
      'additionalProperties': {'type': 'string'},
    },
    'sites': {
      'type': 'object',
      'title': 'Sites',
      'propertyNames': _word(['east', 'west']),
      'additionalProperties': obj({
        'size': {'type': 'integer', 'title': 'Size'},
      }),
    },
    'token': {'type': 'string', 'title': 'Token', 'writeOnly': true},
    'seal': {
      'type': 'string',
      'title': 'Seal',
      'writeOnly': true,
      'readOnly': true,
    },
    'keys': {
      'type': 'array',
      'title': 'Keys',
      'items': {'type': 'string', 'writeOnly': true},
    },
    'blob': {
      'type': 'bytes',
      'title': 'Blob',
      'contentMediaType': 'application/x-pem-file',
    },
    'nothing': {'type': 'bytes', 'title': 'Nothing'},
    'key': {'type': 'bytes', 'title': 'Key', 'writeOnly': true},
    'old': {'type': 'string', 'title': 'Old', 'deprecated': true},
    'group': {
      ...obj({
        'field': {'type': 'string', 'title': 'Field'},
      }),
      'title': 'Group',
    },
    'held': {'type': 'boolean', 'title': 'Held'},
    'waiting': {'type': 'string', 'title': 'Waiting'},
    'closed': {'type': 'string', 'title': 'Closed', 'format': 'closed'},
    'free': {'type': 'string', 'title': 'Free', 'format': 'free'},
    'rare': {'type': 'string', 'title': 'Rare', 'x-advanced': true},
    'lost': {
      'type': 'string',
      'title': 'Lost',
      'x-advanced': true,
      'x-section': 'tune',
    },
  }),
  'required': ['name'],
};

final _form = {
  'sections': [
    {'id': 'net', 'title': 'Network', 'description': 'How to reach it'},
    {'id': 'tune', 'title': 'Tuning', 'description': 'Rarely needed'},
  ],
  'fields': {
    'pick': {'widget': 'radio'},
    'group': {'widget': 'dialog'},
    'level': {'widget': 'slider', 'unit': 'steps'},
    'name': {'placeholder': 'Your name'},
  },
};

Map<String, Object?> _value() => {
  'gone': '88',
  'level': 2,
  'listed': ['fast', '99'],
  'chosen': ['slow'],
  'servers': [
    {'alias': '1'},
    {'alias': '2'},
  ],
  'env': {'11': '22'},
  'zones': {'east': '33'},
  'sites': {
    'east': {'size': 4},
  },
  'token': '44',
  'seal': '55',
  'keys': ['66'],
  'blob': Uint8List.fromList([1, 2, 3]),
  'key': Uint8List.fromList([4, 5]),
  'old': '77',
};

/// Every text the tree of widgets holds, and every one of the semantics.
Set<String> _shown(WidgetTester tester) {
  final out = <String>{};
  void add(String? text) {
    if (text != null && text.isNotEmpty) out.add(text);
  }

  for (final element
      in find.byWidgetPredicate((_) => true, skipOffstage: false).evaluate()) {
    switch (element.widget) {
      case Text(:final data, :final textSpan):
        add(data);
        add(textSpan?.toPlainText());
      case RichText(:final text):
        add(text.toPlainText(includeSemanticsLabels: false));
      case Tooltip(:final message):
        add(message);
      case IconButton(:final tooltip):
        add(tooltip);
      case InputChip(:final tooltip, :final deleteButtonTooltipMessage):
        add(tooltip);
        add(deleteButtonTooltipMessage);
      case ActionChip(:final tooltip):
        add(tooltip);
      case InputDecorator(:final decoration):
        add(decoration.labelText);
        add(decoration.helperText);
        add(decoration.hintText);
        add(decoration.errorText);
        add(decoration.suffixText);
      case EditableText(:final controller, :final obscureText):
        if (!obscureText) add(controller.text);
    }
  }
  for (final node in find.semantics.byPredicate((_) => true).evaluate()) {
    final data = node.getSemanticsData();
    add(data.label);
    add(data.value);
    add(data.hint);
    add(data.tooltip);
    add(data.increasedValue);
    add(data.decreasedValue);
  }
  return out;
}

/// The texts of [texts] with a letter outside a mark, the framework's own
/// words ([theirs]) aside.
List<String> _unmarked(Set<String> texts, Set<String> theirs) {
  final mark = RegExp('«[^«»]*»');
  final letter = RegExp(r'\p{L}', unicode: true);
  return [
    for (final text in texts)
      if (() {
        var left = text;
        // Longest first: one of them is another's beginning.
        for (final own in [
          ...theirs,
        ]..sort((a, b) => b.length.compareTo(a.length))) {
          left = left.replaceAll(own, '');
        }
        while (mark.hasMatch(left)) {
          left = left.replaceAll(mark, '');
        }
        return letter.hasMatch(left);
      }())
        text,
  ];
}

void main() {
  setUpAll(setUpGuatiao);

  for (final framed in [false, true]) {
    testWidgets(
      'every text is the app\'s${framed ? ', drawn in a frame' : ''}',
      (tester) async {
        final semantics = tester.ensureSemantics();
        final paths = <String>{};
        final seen = <String>{};
        final model = await show(
          tester,
          _schema,
          form: _form,
          value: _value(),
          words: Marked(paths),
          unsetChoice: true,
          held: ['held'],
          onPickBytes: (path, field) async => null,
          onSaveBytes: (path, bytes, field) async {},
          frame: framed
              ? (context, slot, control) => Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    ExcludeSemantics(child: Text(slot.title)),
                    ExcludeSemantics(child: Text(slot.help)),
                    control,
                  ],
                )
              : null,
          choicesFor: (slot) => switch (slot.format) {
            'closed' => const FieldChoices(
              ['1'],
              labels: {'1': '«app one»'},
              details: {'1': '«app detail»'},
            ),
            'free' => const FieldChoices(
              ['2'],
              open: true,
              labels: {'2': '«app two»'},
            ),
            _ => null,
          },
          partFor: (slot) =>
              slot.path == 'waiting' ? const FormPartPending('1') : null,
        );
        Future<void> look() async {
          await tester.pumpAndSettle();
          seen.addAll(_shown(tester));
        }

        await look();

        // Refusals: typed text, a bound, the add boxes and what is missing.
        await tester.enterText(textIn('port'), '99');
        await tester.enterText(textIn('count'), '1.5');
        await tester.enterText(textIn('ratio'), '1..2');
        await tester.enterText(
          find.byKey(const Key('form-add-numbers')),
          '1.5',
        );
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await tester.enterText(find.byKey(const Key('form-add-env')), '11');
        await tester.testTextInput.receiveAction(TextInputAction.done);
        await look();
        model.refuse('name', '3', '«reason»');
        await look();

        // Folds, a cleared secret, a secret shown.
        for (final fold in ['form-more-net', 'form-more-tune', 'form-more-']) {
          final found = find.byKey(ValueKey(fold));
          if (found.evaluate().isEmpty) continue;
          await tester.ensureVisible(found);
          await tester.tap(found);
          await look();
        }
        final reveal = find.byTooltip('«reveal»').first;
        await tester.ensureVisible(reveal);
        await tester.tap(reveal);
        await look();
        final clear = find.byKey(const Key('form-clear-token'));
        await tester.ensureVisible(clear);
        await tester.tap(clear);
        await look();

        // Every dropdown opened.
        final dropdowns = find.byWidgetPredicate(
          (widget) =>
              widget is DropdownButtonFormField<int> ||
              widget is DropdownButtonFormField<String>,
        );
        final count = dropdowns.evaluate().length;
        for (var at = 0; at < count; at++) {
          await tester.ensureVisible(dropdowns.at(at));
          await tester.pumpAndSettle();
          await tester.tap(dropdowns.at(at));
          await look();
          await tester.sendKeyEvent(LogicalKeyboardKey.escape);
          await tester.pumpAndSettle();
        }

        // Suggestions under their boxes.
        for (final path in ['host', 'free']) {
          await tester.ensureVisible(field(path));
          await tester.tap(textIn(path));
          await look();
          await tester.sendKeyEvent(LogicalKeyboardKey.escape);
          await tester.pumpAndSettle();
        }

        // The window of a group.
        final edit = find.widgetWithText(TextButton, '«edit»');
        await tester.ensureVisible(edit);
        await tester.tap(edit);
        await look();
        await tester.tap(find.widgetWithText(TextButton, '«close»'));
        await tester.pumpAndSettle();

        // What a saving app shows: the model's own refusals as problems.
        await show(
          tester,
          _schema,
          form: _form,
          words: Marked(paths),
          problems: FormModel(schema: _schema, words: Marked(paths)).check(),
        );
        await look();

        final localizations = MaterialLocalizations.of(
          tester.element(find.byType(IntakeFormView)),
        );
        final theirs = {
          localizations.collapsedIconTapHint,
          localizations.expandedIconTapHint,
          localizations.collapsedHint,
          localizations.expandedHint,
          localizations.expansionTileCollapsedHint,
          localizations.expansionTileExpandedHint,
          localizations.expansionTileCollapsedTapHint,
          localizations.expansionTileExpandedTapHint,
          localizations.modalBarrierDismissLabel,
          localizations.menuDismissLabel,
          localizations.popupMenuLabel,
          localizations.dialogLabel,
          localizations.alertDialogLabel,
        };
        expect(_unmarked(seen, theirs), isEmpty);
        // The test drew what it set out to.
        final drawn = seen.join('\n');
        for (final mark in [
          '«section  net»',
          '«section help  net»',
          '«section  tune»',
          '«choice mode alpha»',
          '«detail mode alpha»',
          '«choice pick two»',
          '«choice host localhost»',
          '«arm shape tcp»',
          '«arm union null»',
          '«custom»',
          '«choice modes fast», «choice modes slow»',
          '«choice chosen slow»',
          '«choice single fast»',
          '«choice listed fast»',
          '«choice zones east»',
          '«choice zones south»',
          '«choice sites west»',
          '«title servers.alias»',
          '«title sites.size»',
          '«media»',
          '«not offered «choice gone 88»»',
          '«taken 11»',
          '«not whole»',
          '«not number»',
          '«invalid maximum»',
          '«reason»',
          '«needed»',
          '«pending»',
          '«keep secret»',
          '«app two»',
          '«app detail»',
        ]) {
          expect(drawn, contains(mark));
        }
        // One path for every entry, and positions and keys left out of it.
        expect(
          paths,
          containsAll([
            'servers[0].alias=servers.alias',
            'servers[1].kind=servers.kind',
            'sites[east].size=sites.size',
            'shape=shape',
          ]),
        );
        semantics.dispose();
      },
    );
  }

  testWidgets('a field path keeps a member whose name is not bare', (
    tester,
  ) async {
    final paths = <String>{};
    await show(
      tester,
      obj({
        'a.b': obj({
          'c': {'type': 'string'},
        }),
        'map': {
          'type': 'object',
          'additionalProperties': obj({
            'd.e': {'type': 'string'},
          }),
        },
      }),
      value: {
        'map': {'k.1': <String, Object?>{}},
      },
      words: Marked(paths),
    );
    expect(
      paths,
      containsAll(['[a.b]=[a.b]', 'map[k.1]=map', 'map[k.1][d.e]=map[d.e]']),
    );
  });
}
