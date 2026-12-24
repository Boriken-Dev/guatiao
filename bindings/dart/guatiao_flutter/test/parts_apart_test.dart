// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// What one part holds never leaves with another: hidden with the choice,
// flat with nothing known of either, stored with no choice made.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';

import 'harness.dart';

const _secret = 'secret-of-a';

Map<String, Object?> settings() => obj({
  'token': {'type': 'string', 'x-sensitive': true},
});

String? _chosen(FormFieldSlot field) =>
    switch (field.holder?.asMap()['provider']?.toDart()) {
      final String chosen => chosen,
      _ => null,
    };

FormPart? _ready(FormFieldSlot field) {
  if (field.schema.format != 'settings') return null;
  final chosen = _chosen(field);
  return chosen == null ? null : FormPartReady(chosen, schema: settings());
}

FormModel model(
  Map<String, Object?> value,
  PartFor partFor, {
  Map<String, Object?>? form,
}) {
  final m = FormModel(
    schema: obj({
      'provider': {'type': 'string'},
      'settings': {'type': 'object', 'format': 'settings'},
    }),
    form: form,
    value: value,
    partFor: partFor,
  );
  addTearDown(m.dispose);
  return m;
}

void main() {
  setUpAll(setUpGuatiao);

  test('a field hidden by the choice of another id leaves nothing behind', () {
    final m = model(
      {
        'provider': 'a',
        'settings': {'token': _secret},
      },
      _ready,
      form: {
        'fields': {
          'settings': {
            'visibleWhen': {'field': 'provider', 'equals': 'a'},
          },
        },
      },
    );
    m.setText('provider', 'b');
    expect(m.isVisible('', 'settings'), isFalse);
    expect('${m.value()}', isNot(contains(_secret)));
    expect('${m.shownValue()}', isNot(contains(_secret)));
    m.setText('provider', 'a');
    expect(m.shownValue(), {
      'provider': 'a',
      'settings': {'token': _secret},
    });
  });

  test('a field hidden from the start knows whose its value is', () {
    final m = model(
      {
        'provider': 'b',
        'settings': {'token': _secret},
      },
      _ready,
      form: {
        'fields': {
          'settings': {
            'visibleWhen': {'field': 'provider', 'equals': 'a'},
          },
        },
      },
    );
    m.setText('provider', 'a');
    expect(m.isVisible('', 'settings'), isTrue);
    expect('${m.value()}', isNot(contains(_secret)));
  });

  test('what is stored with no part chosen goes to none that is', () {
    final m = model({
      'settings': {'token': _secret},
    }, _ready);
    m.setText('provider', 'a');
    expect('${m.value()}', isNot(contains(_secret)));
    m.setText('provider', 'b');
    expect('${m.value()}', isNot(contains(_secret)));
    m.setText('provider', '');
    expect(m.value(), {
      'settings': {'token': _secret},
    });
  });

  for (final (name, answer) in <(String, FormPart Function(String id))>[
    ('unknown', (id) => FormPartUnknown(id, 'No host.', beside: true)),
    ('pending', (id) => FormPartPending(id, beside: true)),
  ]) {
    test('flat settings stay with their id while each is $name', () {
      FormPart? ask(FormFieldSlot field) => field.schema.format != 'settings'
          ? null
          : switch (_chosen(field)) {
              final chosen? => answer(chosen),
              _ => null,
            };
      final m = model({'provider': 'a', 'token': _secret, 'url': 'u'}, ask);
      expect(m.value(), {'provider': 'a', 'token': _secret, 'url': 'u'});
      m.setText('provider', 'b');
      expect(m.value(), {'provider': 'b'});
      m.setText('provider', 'a');
      expect(m.value(), {'provider': 'a', 'token': _secret, 'url': 'u'});
    });
  }

  test('flat settings stay with their id when it was ready and the next is '
      'unknown', () {
    FormPart? ask(FormFieldSlot field) => field.schema.format != 'settings'
        ? null
        : _chosen(field) == 'a'
        ? FormPartReady('a', schema: settings(), beside: true)
        : FormPartUnknown('${_chosen(field)}', 'No host.', beside: true);
    final m = model({'provider': 'a', 'token': _secret}, ask);
    m.setText('provider', 'b');
    expect(m.value(), {'provider': 'b'});
    m.setText('provider', 'c');
    expect(m.value(), {'provider': 'c'});
    m.setText('provider', 'a');
    expect(m.value(), {'provider': 'a', 'token': _secret});
  });
}
