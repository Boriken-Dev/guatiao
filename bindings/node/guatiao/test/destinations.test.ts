// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A stored secret does not follow a changed destination: the shared vectors
// every language runs, and what a refusal says.

import { readFileSync } from 'node:fs';
import path from 'node:path';
import { inspect } from 'node:util';

import { describe, expect, it } from 'vitest';

import { BadValue, type Bound, SecretsRefused, Value, WrongKind, destinationsChanged, unredact } from '../src/index.js';
import { REPO } from './setup.js';

interface Case {
  name: string;
  schema: unknown;
  stored: unknown;
  submitted: unknown;
  placeholder: string;
  changed: Bound[];
  refused?: Bound[];
  value?: unknown;
}

const FILE = path.join(REPO, 'crates', 'guatiao', 'tests', 'vectors', 'destinations.json');
const { cases } = JSON.parse(readFileSync(FILE, 'utf8')) as { cases: Case[] };
const refusals = cases.filter((c) => c.refused !== undefined);

function refusalOf(c: Case): SecretsRefused {
  try {
    unredact(c.schema, c.submitted, c.stored, c.placeholder).close();
  } catch (e) {
    if (e instanceof SecretsRefused) return e;
    throw e;
  }
  throw new Error(`${c.name}: nothing was refused`);
}

describe('the shared vectors', () => {
  it('are there', () => {
    expect(cases.length).toBeGreaterThan(0);
    expect(refusals.length).toBeGreaterThan(0);
  });

  it.each(cases)('$name', (c) => {
    expect(destinationsChanged(c.schema, c.submitted, c.stored, c.placeholder)).toStrictEqual(c.changed);
    if (c.refused !== undefined) {
      expect(refusalOf(c).refused).toStrictEqual(c.refused);
    } else {
      using value = unredact(c.schema, c.submitted, c.stored, c.placeholder);
      expect(value.toJS()).toEqual(c.value);
    }
  });

  it('show no secret in a refusal', () => {
    for (const c of refusals) {
      const error = refusalOf(c);
      const changed = destinationsChanged(c.schema, c.submitted, c.stored, c.placeholder);
      // Every secret of the file starts so.
      const shown = [String(error), error.message, inspect(error), JSON.stringify([error.refused, changed])].join('\n');
      expect(shown, c.name).not.toContain('s3cret');
      for (const { key } of error.refused) expect(error.message).toContain(key);
    }
  });
});

describe('a refusal', () => {
  it('is a BadValue that names each secret', () => {
    const error = new SecretsRefused([{ key: 'server.password', by: 'server.host' }, { key: 'token' }]);
    expect(error).toBeInstanceOf(BadValue);
    expect(error.name).toBe('SecretsRefused');
    expect(error.status).toBe(BadValue.STATUS);
    expect(error.message).toBe(
      "these secrets have to be typed again: 'server.password' ('server.host' changed), 'token' (nothing is stored for it)",
    );
  });

  it('is not what any other failure is', () => {
    // Nested past the walk's bound, a position the schema does describe.
    let deep: unknown = 'x';
    let schema: unknown = { type: 'string' };
    for (let i = 0; i < 200; i += 1) {
      deep = [deep];
      schema = { type: 'array', items: schema };
    }
    let error: unknown;
    try {
      unredact(schema, deep, deep);
    } catch (e) {
      error = e;
    }
    expect(error).toBeInstanceOf(BadValue);
    expect(error).not.toBeInstanceOf(SecretsRefused);
    expect(() => unredact(5, {}, {})).toThrow(WrongKind);
    expect(() => destinationsChanged(5, {}, {})).toThrow(WrongKind);
  });

  it('leaves the values it was given usable', () => {
    const c = refusals[0]!;
    using schema = new Value(c.schema);
    using doc = new Value({ form: c.submitted });
    expect(() => unredact(schema, doc.asMap().get('form'), c.stored, c.placeholder)).toThrow(SecretsRefused);
    expect(doc.toJS()).toEqual({ form: c.submitted });
  });
});
