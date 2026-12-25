// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/// The floor hash of a kind born in Dart comes from the library, on the
/// VM and in a browser alike: the hash `#[guatiao::kind]` gives a slot,
/// an optional slot hashed with the rest, and a refusal naming where.
library;

import 'dart:convert';

import 'package:guatiao/guatiao.dart' show BadValue;
import 'package:guatiao/src/kind_describer.dart'
    show floorHashOf, generationHashesOf;
import 'package:guatiao/src/kind_generator.dart' show generateKinds;
import 'package:test/test.dart';

import 'support.dart';

void main() {
  setUpAll(setUpLibrary);

  const greet = {
    'name': 'greet',
    'required': true,
    'fallible': true,
    'args': [
      {'name': 'name', 'type': 'str'},
    ],
    'answer': {'type': 'map'},
  };

  test('the greeter kind hashes as Rust hashes it', () {
    expect(floorHashOf(false, [greet]), 2695856491);
  });

  test('an optional slot is hashed with the rest', () {
    final shout = {
      'name': 'shout',
      'required': false,
      'fallible': false,
      'args': [
        {'name': 'name', 'type': 'str'},
      ],
      'answer': {'type': 'text'},
    };
    expect(floorHashOf(false, [greet, shout]), 1283548087);
    expect(
      floorHashOf(false, [greet]),
      isNot(floorHashOf(false, [greet, shout])),
    );
  });

  test('slots that are not a description are refused, naming where', () {
    expect(
      () => floorHashOf(false, [
        {
          'name': 'x',
          'required': true,
          'fallible': false,
          'args': [
            {'name': 'a', 'type': 'u256'},
          ],
        },
      ]),
      throwsA(
        isA<BadValue>().having(
          (e) => e.toString(),
          'message',
          contains('slots[0].args[0].type'),
        ),
      ),
    );
  });

  test(
    'each generation of a kind that grew hashes as Rust hashes the '
    'shared vectors, and what they refuse is refused in their words',
    () async {
      final vectors =
          jsonDecode(
                await readRepoText([
                  'crates',
                  'guatiao-derive',
                  'tests',
                  'vectors',
                  'floor_hash.json',
                ]),
              )
              as Map<String, Object?>;
      final grown = (vectors['generations']! as List).cast<Map>();
      expect(grown.length, greaterThanOrEqualTo(2));
      expect(grown.any((v) => v['object'] == true), isTrue);
      for (final v in grown) {
        final slots = [
          for (final s in v['slots'] as List)
            (s as Map).cast<String, Object?>(),
        ];
        final object = v['object'] as bool;
        expect(
          floorHashOf(object, slots),
          v['floor_hash'],
          reason: '${v['name']}',
        );
        expect(
          generationHashesOf(object, slots),
          v['generations'],
          reason: '${v['name']}',
        );
      }
      final refused = (vectors['generations_refused']! as List).cast<Map>();
      expect(refused.length, greaterThanOrEqualTo(3));
      for (final v in refused) {
        final why = v['why'] as String;
        final slots = [
          for (final s in v['slots'] as List)
            (s as Map).cast<String, Object?>(),
        ];
        expect(
          () => generationHashesOf(v['object'] as bool, slots),
          throwsA(
            isA<BadValue>().having(
              (e) => e.toString(),
              'message',
              contains(why),
            ),
          ),
          reason: '${v['name']}',
        );
        final document = <String, Object?>{
          'kinds': [
            {
              'name': v['name'],
              'floor_hash': 1,
              'object': v['object'],
              'slots': slots,
            },
          ],
        };
        expect(
          () => generateKinds(document),
          throwsA(
            isA<FormatException>().having(
              (e) => e.message,
              'message',
              contains(why),
            ),
          ),
          reason: '${v['name']}',
        );
      }
    },
  );
}
