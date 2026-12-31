// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Where a value's secrets stand: the shared vectors every language runs, and
// what the answer shows.

import { readFileSync } from 'node:fs';
import path from 'node:path';
import { inspect } from 'node:util';

import { describe, expect, it } from 'vitest';

import { type SecretPlace, Value, WrongKind, redact, secretPlaces } from '../src/index.js';
import { REPO } from './setup.js';

interface Case {
  name: string;
  schema: unknown;
  value: unknown;
  placeholder: string;
  places: SecretPlace[];
  redacted: unknown;
}

const FILE = path.join(REPO, 'crates', 'guatiao', 'tests', 'vectors', 'secret_places.json');
const { cases } = JSON.parse(readFileSync(FILE, 'utf8')) as { cases: Case[] };

describe('the shared vectors', () => {
  it('are there', () => {
    expect(cases.length).toBeGreaterThan(0);
  });

  it.each(cases)('$name', (c) => {
    const found = secretPlaces(c.schema, c.value);
    expect(found).toStrictEqual(c.places);
    using hidden = redact(c.schema, c.value, c.placeholder);
    expect(hidden.toJS()).toEqual(c.redacted);
    // No value is in the answer; every secret of the file starts so.
    expect([JSON.stringify(found), inspect(found)].join('\n')).not.toContain('s3cret');
  });
});

describe('secretPlaces', () => {
  it('answers a path and a flag, and leaves the values it was given usable', () => {
    const schema = { type: 'object', properties: { password: { type: 'string', 'x-sensitive': true } } };
    using given = new Value(schema);
    using doc = new Value({ form: { password: 's3cret-1', extra: 1 } });
    const found = secretPlaces(given, doc.asMap().get('form'));
    expect(found).toStrictEqual([
      { key: 'password', declared: true },
      { key: 'extra', declared: false },
    ]);
    expect(doc.toJS()).toEqual({ form: { password: 's3cret-1', extra: 1 } });
  });

  it('refuses a schema that is no map', () => {
    expect(() => secretPlaces(5, {})).toThrow(WrongKind);
  });
});
