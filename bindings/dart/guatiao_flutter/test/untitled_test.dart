// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A member whose schema has no `title` is called by its property's name.
import 'package:flutter_test/flutter_test.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'harness.dart';

const text = {'type': 'string'};

/// The words of an application that names one field.
class Named extends FormWords {
  const Named();

  @override
  FieldText? textOf(String path, String fieldPath, FieldSchema field) =>
      path == 'lend_seconds' ? const FieldText(title: 'Loan') : null;
}

void main() {
  setUpAll(setUpGuatiao);

  testWidgets('a name is written for a person', (tester) async {
    const written = {
      'lend_seconds': 'Lend seconds',
      'lendMinutes': 'Lend minutes',
      'Keep-Alive': 'Keep alive',
      'serverURL': 'Server URL',
      'userIDs': 'User IDs',
      'HTTPPort': 'HTTP port',
      'sha256Sum': 'Sha256 sum',
      'año_fiscal': 'Año fiscal',
      'tls.ca': 'Tls.ca',
      '__': '__',
    };
    await show(tester, obj({for (final name in written.keys) name: text}));
    for (final name in written.values) {
      expect(find.text(name), findsOneWidget, reason: name);
    }
  });

  testWidgets('each control of a member without a title is called so', (
    tester,
  ) async {
    await show(
      tester,
      {
        'type': 'object',
        'required': ['host_name'],
        'properties': {
          'host_name': text,
          'log_level': {
            'type': 'string',
            'enum': ['a', 'b'],
          },
          'use_tls': {'type': 'boolean'},
          'keep_alive': {'type': 'boolean'},
          'run_mode': {
            'type': 'string',
            'enum': ['a', 'b'],
          },
          'max_load': {'type': 'integer', 'minimum': 0, 'maximum': 10},
          'key_file': {'type': 'bytes'},
          'retry_policy': obj({'max_tries': text}),
          'proxy_settings': obj({'proxy_host': text}),
          'extra_hosts': {'type': 'array', 'items': text},
          'old_name': {'type': 'string', 'deprecated': true},
        },
      },
      form: {
        'sections': <Object?>[],
        'fields': {
          'keep_alive': {'widget': 'checkbox'},
          'run_mode': {'widget': 'radio'},
          'max_load': {'widget': 'slider'},
          'proxy_settings': {'widget': 'dialog'},
        },
      },
      value: {'old_name': 'x'},
    );
    for (final name in [
      'Host name (required)',
      'Log level',
      'Use tls',
      'Keep alive',
      'Run mode',
      'Max load',
      'Key file',
      'Retry policy',
      'Max tries',
      'Proxy settings',
      'Extra hosts',
      'Add to Extra hosts',
      'Old name (deprecated)',
    ]) {
      expect(find.text(name), findsOneWidget, reason: name);
    }
    await tester.tap(find.byKey(const Key('form-open-proxy_settings')));
    await tester.pumpAndSettle();
    expect(
      find.descendant(
        of: find.byType(AlertDialog),
        matching: find.text('Proxy settings'),
      ),
      findsOneWidget,
    );
    expect(find.text('Proxy host'), findsOneWidget);
  });

  testWidgets('lists, maps and their members are called so; entries are not', (
    tester,
  ) async {
    await show(
      tester,
      obj({
        'ssh_agents': {
          'type': 'array',
          'items': obj({'agent_name': text}),
        },
        'env_vars': {'type': 'object', 'additionalProperties': text},
        'by_host': {
          'type': 'object',
          'additionalProperties': obj({'port_number': text}),
        },
      }),
      value: {
        'ssh_agents': [
          {'agent_name': 'a'},
          {'agent_name': 'b'},
        ],
        'env_vars': {'MY_VAR': '1'},
        'by_host': {
          'web_one': {'port_number': '1'},
        },
      },
    );
    for (final name in [
      'Ssh agents',
      'Add to Ssh agents',
      'Ssh agents 1',
      'Ssh agents 2',
      'Env vars',
      'Add to Env vars: name',
      'By host',
      'Add to By host: name',
      // A key of a map is the entry's name as it stands.
      'MY_VAR',
      'Value of MY_VAR',
      'web_one',
      'Port number',
    ]) {
      expect(find.text(name), findsOneWidget, reason: name);
    }
    expect(find.text('Agent name'), findsNWidgets(2));
    for (final tooltip in [
      'Remove Ssh agents 1',
      'Move Ssh agents 2 up',
      'Remove MY_VAR',
      'Remove web_one',
    ]) {
      expect(find.byTooltip(tooltip), findsOneWidget, reason: tooltip);
    }
  });

  testWidgets('the fields of an arm are called so', (tester) async {
    await show(
      tester,
      obj({
        'log_to': {
          'type': 'object',
          'x-variant-tag': 'kind',
          'oneOf': [
            obj({
              'kind': {'const': 'file'},
              'file_path': text,
            }),
          ],
        },
        'time_limit': {
          'anyOf': [
            {'const': 'none'},
            obj({'max_hours': text}),
          ],
        },
      }),
      value: {
        'log_to': {'kind': 'file'},
        'time_limit': {'max_hours': '1'},
      },
    );
    for (final name in ['Log to', 'File path', 'Time limit', 'Max hours']) {
      expect(find.text(name), findsOneWidget, reason: name);
    }
  });

  testWidgets('the app\'s words and the schema\'s title come first', (
    tester,
  ) async {
    await show(
      tester,
      obj({
        'lend_seconds': text,
        'keep_days': {'type': 'string', 'title': 'Kept for'},
        'hold_hours': text,
      }),
      words: const Named(),
    );
    expect(find.text('Loan'), findsOneWidget);
    expect(find.text('Kept for'), findsOneWidget);
    expect(find.text('Hold hours'), findsOneWidget);
    expect(find.text('Lend seconds'), findsNothing);
    expect(find.text('Keep days'), findsNothing);
  });

  testWidgets('a slot, a frame and a screen reader hear the same name', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    final slots = <String, String>{};
    final parts = <String, String>{};
    final entries = <String>[];
    final model = await show(
      tester,
      obj({
        'use_tls': {'type': 'boolean'},
        'ssh_agents': {
          'type': 'array',
          'items': obj({'agent_name': text}),
        },
      }),
      value: {
        'ssh_agents': [<String, Object?>{}],
      },
      partFor: (slot) {
        parts[slot.path] = slot.title;
        return null;
      },
      frame: (context, slot, control) {
        slots[slot.path] = slot.title;
        return control;
      },
      entryBuilder: (context, entry, standard) {
        entries.add(entry.title);
        return standard;
      },
    );
    const names = {
      'use_tls': 'Use tls',
      'ssh_agents': 'Ssh agents',
      'ssh_agents[0].agent_name': 'Agent name',
    };
    expect(slots, names);
    expect(parts, names);
    expect(entries, everyElement('Ssh agents 1'));
    expect(find.bySemanticsLabel(RegExp('^Use tls')), findsOneWidget);
    // The fallback is the form's: the schema says what it says.
    expect(model.field('use_tls')!.title, '');
    handle.dispose();
  });
}
