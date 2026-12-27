// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

import 'dart:typed_data';

import 'package:flutter/services.dart' show LogicalKeyboardKey;
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

/// Every word of the form in Spanish.
class Palabras extends FormWords {
  const Palabras();

  @override
  FieldText? textOf(String path, String fieldPath, FieldSchema field) =>
      path == 'port'
      ? const FieldText(title: 'Puerto', help: 'Donde escucha')
      : null;
  @override
  String requiredTitle(String title) => '$title (obligatorio)';
  @override
  String defaultIs(String shown) => 'Por omisión: $shown';
  @override
  String get switchedOn => 'encendido';
  @override
  String get switchedOff => 'apagado';
  @override
  String number(num value) => '$value';
  @override
  String several(List<String> values) => values.join(' y ');
  @override
  String get notSet => 'Sin valor';
  @override
  String get trueChoice => 'Sí';
  @override
  String get falseChoice => 'No';
  @override
  String notOffered(String label) => '$label (ya no se ofrece)';
  @override
  String moveUp(String what) => 'Subir $what';
  @override
  String moveDown(String what) => 'Bajar $what';
  @override
  String get none => 'Ninguno';
  @override
  String get byDefault => 'Por omisión';
  @override
  String get custom => 'A medida';
  @override
  String get moreSettings => 'Más ajustes';
  @override
  String get secretHeld => 'Guardado; escriba para cambiarlo';
  @override
  String get reveal => 'Mostrar';
  @override
  String get conceal => 'Ocultar';
  @override
  String get copy => 'Copiar';
  @override
  String get clearSecret => 'Borrar';
  @override
  String get keepSecret => 'Conservar el guardado';
  @override
  String get empty => 'Vacío';
  @override
  String get held => 'Guardado';
  @override
  String bytes(int count) => '$count octetos';
  @override
  String get choose => 'Elegir';
  @override
  String get save => 'Guardar';
  @override
  String get clear => 'Vaciar';
  @override
  String get edit => 'Editar';
  @override
  String get view => 'Ver';
  @override
  String get close => 'Cerrar';
  @override
  String entry(String title, int position) => '$title n.º $position';
  @override
  String addTo(String title) => 'Añadir a $title';
  @override
  String get add => 'Añadir';
  @override
  String remove(String what) => 'Quitar $what';
  @override
  String removeEntry(int position) => 'Quitar la entrada $position';
  @override
  String newKey(String title) => 'Nombre nuevo en $title';
  @override
  String valueOf(String key) => 'Valor de $key';
  @override
  String get notBoolean => 'Sí o no, por favor.';
  @override
  String get notWhole => 'Un número entero, por favor.';
  @override
  String get notNumber => 'Un número, por favor.';
  @override
  String get notBase64 => 'Esto no se lee como datos.';
  @override
  String needed(FieldSchema field) => 'Hace falta.';
  @override
  String keyTaken(String key) => '$key ya está.';
  @override
  String invalid(FieldSchema field, FormRefusal refusal) =>
      switch (refusal.keyword) {
        'minimum' => 'Como mínimo ${refusal.limit}.',
        'maximum' => 'Como máximo ${refusal.limit}.',
        'minLength' => 'Al menos ${refusal.limit} letras.',
        'maxLength' => 'Como mucho ${refusal.limit} letras.',
        'multipleOf' => 'Un múltiplo de ${refusal.limit}.',
        _ => 'Valor no válido.',
      };
}

final schema = {
  ...obj({
    'nombre': {'type': 'string', 'title': 'Nombre'},
    'port': {'type': 'integer', 'title': 'Port', 'minimum': 1},
    'veces': {'type': 'integer', 'title': 'Veces', 'default': 3},
    'activo': {'type': 'boolean', 'title': 'Activo', 'default': true},
    'clave': {
      'type': 'string',
      'title': 'Clave',
      'x-sensitive': true,
      'minLength': 8,
    },
    'vista': {
      'type': 'string',
      'title': 'Vista',
      'x-sensitive': true,
      'readOnly': true,
    },
    'modo': {
      'title': 'Modo',
      'enum': ['rapido', 'lento'],
      'x-enum-labels': {'rapido': 'Rápido', 'lento': 'Lento'},
      'default': 'rapido',
    },
    'otro': {
      'title': 'Otro',
      'enum': ['uno', 'dos'],
    },
    'cuenta': {'type': 'string', 'title': 'Cuenta', 'format': 'cuenta'},
    'etiquetas': {
      'type': 'array',
      'title': 'Etiquetas',
      'items': {'type': 'string'},
      'default': ['casa', 'obra'],
    },
    'secretos': {
      'type': 'array',
      'title': 'Secretos',
      'items': {'type': 'string', 'x-sensitive': true},
    },
    'agentes': {
      'type': 'array',
      'title': 'Agentes',
      'items': obj({
        'alias': {'type': 'string', 'title': 'Alias'},
      }),
    },
    'entorno': {
      'type': 'object',
      'title': 'Entorno',
      'additionalProperties': {'type': 'string'},
    },
    'equipos': {
      'type': 'object',
      'title': 'Equipos',
      'additionalProperties': obj({
        'puesto': {'type': 'integer', 'title': 'Puesto'},
      }),
    },
    'datos': {
      'type': 'bytes',
      'title': 'Datos',
      'contentMediaType': 'image/png',
    },
    'llave': {'type': 'bytes', 'title': 'Llave', 'x-sensitive': true},
    'acceso': {
      'title': 'Acceso',
      'anyOf': [
        {
          'enum': ['abierto'],
        },
        obj({
          'usuario': {'type': 'string', 'title': 'Usuario'},
        }),
      ],
    },
    'forma': {
      'title': 'Forma',
      'x-variant-tag': 'tipo',
      'oneOf': [
        obj({
          'tipo': {'const': 'circulo'},
        }),
      ],
    },
    'limite': {
      'title': 'Límite',
      'anyOf': [
        {'type': 'integer'},
        {
          'enum': ['ilimitado'],
          'x-enum-labels': {'ilimitado': 'Ilimitado'},
        },
      ],
    },
    'listas': {
      'title': 'Listas',
      'anyOf': [
        {
          'type': 'array',
          'items': {'type': 'string'},
        },
        {
          'type': 'array',
          'items': {'type': 'integer'},
        },
      ],
    },
    'grupo': {
      ...obj({
        'campo': {'type': 'string', 'title': 'Campo'},
      }),
      'title': 'Grupo',
    },
    'raro': {'type': 'string', 'title': 'Raro', 'x-advanced': true},
  }),
  'required': ['nombre'],
};

final form = {
  'fields': {
    'grupo': {'widget': 'dialog'},
  },
};

final value = {
  'clave': 'guardada-1',
  'vista': 'secreta-2',
  'secretos': ['oculto'],
  'agentes': [
    {'alias': 'ana'},
  ],
  'entorno': {'RUTA': '/bin'},
  'equipos': {
    'norte': {'puesto': 1},
  },
  'datos': Uint8List.fromList([1, 2, 3]),
  'llave': Uint8List.fromList([4, 5]),
};

/// Every text the tree of widgets holds for a person to read or hear.
Set<String> shown(WidgetTester tester) {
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
        add(text.toPlainText());
      case Tooltip(:final message):
        add(message);
      case IconButton(:final tooltip):
        add(tooltip);
      case InputChip(:final tooltip, :final deleteButtonTooltipMessage):
        add(tooltip);
        add(deleteButtonTooltipMessage);
      case InputDecorator(:final decoration):
        add(decoration.labelText);
        add(decoration.helperText);
        add(decoration.hintText);
        add(decoration.errorText);
        add(decoration.suffixText);
      case Semantics(:final properties):
        add(properties.label);
        add(properties.hint);
        add(properties.tooltip);
    }
  }
  return out;
}

Set<String> words(Iterable<String> texts) => {
  for (final text in texts)
    for (final word in text.toLowerCase().split(
      RegExp(r'[^\p{L}]+', unicode: true),
    ))
      if (word.length > 1) word,
};

/// The words of what the app gave: what the schema and the form say (not
/// their keywords), and the value.
Set<String> appWords() {
  final texts = <String>[];
  void walk(Object? node, {required bool keys}) {
    switch (node) {
      case final String text:
        texts.add(text);
      case final Map<Object?, Object?> map:
        for (final MapEntry(:key, :value) in map.entries) {
          if (keys) walk(key, keys: keys);
          walk(value, keys: keys);
        }
      case final List<Object?> list:
        for (final item in list) {
          walk(item, keys: keys);
        }
    }
  }

  walk(schema, keys: false);
  walk(form, keys: false);
  walk(value, keys: true);
  texts.addAll(['Puerto', 'Donde escucha', 'Ninguna']);
  return words(texts);
}

Future<Set<String>> drawn(WidgetTester tester, FormWords inWords) async {
  final m = FormModel(schema: schema, form: form, value: value, words: inWords);
  addTearDown(m.dispose);
  m
    ..setText('port', '0')
    ..setText('veces', 'tres');
  tester.view.physicalSize = const Size(900, 6000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    MaterialApp(
      home: Scaffold(
        body: SingleChildScrollView(
          child: IntakeFormView(
            model: m,
            problems: m.check(),
            choicesFor: (slot) => slot.format == null
                ? null
                : const FieldChoices(['a', 'b'], labels: {'a': 'Ninguna'}),
            onPickBytes: (path, field) async => null,
            onSaveBytes: (path, bytes, field) async {},
          ),
        ),
      ),
    ),
  );
  final texts = shown(tester);
  // Closed, a choice shows only what is chosen.
  await tester.tap(find.byKey(const Key('form-field-acceso')));
  await tester.pumpAndSettle();
  texts.addAll(shown(tester));
  await tester.sendKeyEvent(LogicalKeyboardKey.escape);
  await tester.pumpAndSettle();
  await tester.tap(find.byKey(const Key('form-open-grupo')));
  await tester.pumpAndSettle();
  texts.addAll(shown(tester));
  await tester.tap(find.byKey(const Key('form-close-grupo')));
  await tester.pumpAndSettle();
  // A typed text that breaks the field's own schema, in the app's words.
  m.setText('clave', 'corta');
  texts.addAll(m.issues.values);
  texts.addAll(m.check().values);
  texts.add(m.addToMap('entorno', 'RUTA') ?? '');
  return texts;
}

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('a form in Spanish shows no English', (tester) async {
    // Flutter's own words (an expansion tile's hint, a dialog's label) are
    // the app's MaterialLocalizations, not the form's.
    const material = DefaultMaterialLocalizations();
    final flutterWords = words([
      material.collapsedHint,
      material.expandedHint,
      material.expansionTileCollapsedHint,
      material.expansionTileExpandedHint,
      material.expansionTileCollapsedTapHint,
      material.expansionTileExpandedTapHint,
      material.modalBarrierDismissLabel,
      material.alertDialogLabel,
      material.dialogLabel,
      material.popupMenuLabel,
    ]);
    final english = words(await drawn(tester, const FormWords()))
        .difference(appWords())
        .difference(flutterWords);
    // What the English form drew of its own, so the Spanish one is seen
    // drawing each of these places.
    expect(
      english,
      containsAll([
        'required',
        'default',
        'not',
        'set',
        'none',
        'custom',
        'settings',
        'show',
        'copy',
        'clear',
        'choose',
        'save',
        'edit',
        'close',
        'add',
        'remove',
        'entry',
        'name',
        'value',
        'least',
        'whole',
        'please',
        'needed',
        'expects',
        'there',
        'already',
      ]),
    );
    final spanish = await drawn(tester, const Palabras());
    expect(words(spanish).intersection(english), isEmpty);
    expect(spanish, contains('Puerto'));
    expect(spanish, contains('Donde escucha'));
    expect(spanish, isNot(contains('Port')));
    expect(spanish, contains('Al menos 8 letras.'));
  });

  test('a typed number past a bound is worded with its field and unit', () {
    final m = FormModel(
      schema: obj({
        'wait': {
          'type': 'integer',
          'format': 'seconds',
          'minimum': 1,
          'maximum': 100,
        },
        'share': {'type': 'number', 'minimum': 0.5, 'maximum': 1},
      }),
      words: const _InUnits(),
    );
    addTearDown(m.dispose);
    m.setText('wait', '0');
    expect(m.issues['wait'], 'minimum 1 seconds');
    m.setText('wait', '101');
    expect(m.issues['wait'], 'maximum 100 seconds');
    m.setText('share', '0.25');
    expect(m.issues['share'], 'minimum 0.5 null');
    m.setText('share', '2');
    expect(m.issues['share'], 'maximum 1 null');
    m.setText('wait', '5');
    expect(m.issues, isNot(contains('wait')));
  });

  test('a refusal is worded by the keyword that refused and its limit', () {
    final model = FormModel(
      schema: obj({
        'clave': {'type': 'string', 'minLength': 8},
        'codigo': {'type': 'string', 'maxLength': 2},
        'paso': {'type': 'integer', 'multipleOf': 5},
      }),
      words: const Palabras(),
    );
    addTearDown(model.dispose);
    model
      ..setText('clave', 'corta')
      ..setText('codigo', 'abc')
      ..setText('paso', '7');
    expect(model.issues, {
      'clave': 'Al menos 8 letras.',
      'codigo': 'Como mucho 2 letras.',
      'paso': 'Un múltiplo de 5.',
    });
  });

  test('the English words keep the library\'s sentence', () {
    final seen = <FormRefusal>[];
    final model = FormModel(
      schema: obj({
        'codigo': {'type': 'string', 'maxLength': 2},
      }),
      words: _Seeing(seen),
    );
    addTearDown(model.dispose);
    model.setText('codigo', 'abc');
    expect(model.issues['codigo'], 'Expects text of at most 2 characters.');
    expect(seen.single.keyword, 'maxLength');
    expect(seen.single.limit, 2);
    expect(seen.single.expected, 'text of at most 2 characters');
    expect(seen.single.message, isNot(contains('abc')));
  });
}

/// The English words, keeping each refusal they are given.
class _Seeing extends FormWords {
  const _Seeing(this.seen);

  final List<FormRefusal> seen;

  @override
  String invalid(FieldSchema field, FormRefusal refusal) {
    seen.add(refusal);
    return super.invalid(field, refusal);
  }
}

/// Words a refusal by its keyword, its limit and the field's `format`.
class _InUnits extends FormWords {
  const _InUnits();

  @override
  String invalid(FieldSchema field, FormRefusal refusal) =>
      '${refusal.keyword} ${refusal.limit} ${field.format}';
}
