// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// redact: a copy with every secret the schema marks hidden.

import { describe, expect, it } from 'vitest';

import { BadValue, Value, WrongKind, redact, unredact } from '../src/index.js';

const SCHEMA = {
  type: 'object',
  properties: {
    user: { type: 'string' },
    password: { type: 'string', writeOnly: true, 'x-sensitive': true },
    token: { type: 'string', writeOnly: true },
    tls: { type: 'object', properties: { ca: { type: 'string' }, key: { $ref: '#/$defs/Key' } } },
    recovery: { type: 'array', items: { type: 'string', 'x-sensitive': true } },
  },
  $defs: { Key: { type: 'string', 'x-sensitive': true } },
};

const LOGIN = {
  user: 'ana',
  password: 'hunter2',
  token: 'tok-9f',
  tls: { ca: '/etc/ca.pem', key: '-----BEGIN KEY-----' },
  recovery: ['r1', 'r2'],
};

describe('redact', () => {
  it('hides every secret at any depth', () => {
    using shown = redact(SCHEMA, LOGIN);
    expect(shown.toJS()).toEqual({
      user: 'ana',
      password: '[redacted]',
      token: '[redacted]',
      tls: { ca: '/etc/ca.pem', key: '[redacted]' },
      recovery: ['[redacted]', '[redacted]'],
    });
  });

  it('takes values and refs as they are', () => {
    using schema = new Value(SCHEMA);
    using doc = new Value({ inner: LOGIN });
    using shown = redact(schema, doc.asMap().get('inner'), '***');
    expect(shown.asMap().get('password')!.toJS()).toBe('***');
    expect(shown.asMap().get('user')!.toJS()).toBe('ana');
  });

  it('hides an undeclared key, and refuses a schema that is not a map', () => {
    using shown = redact(SCHEMA, { user: 'ana', extra: '?' }, '*');
    expect(shown.toJS()).toEqual({ user: 'ana', extra: '*' });
    expect(() => redact(5, LOGIN)).toThrow(WrongKind);
  });
});

describe('unredact', () => {
  it('puts untouched secrets back and keeps retyped ones', () => {
    let form: Record<string, any>;
    {
      using shown = redact(SCHEMA, LOGIN);
      form = shown.toJS() as Record<string, any>;
    }
    {
      using same = unredact(SCHEMA, form, LOGIN);
      expect(same.toJS()).toEqual(LOGIN);
    }
    form.password = 'new password';
    form.recovery[1] = 'typed';
    using back = unredact(SCHEMA, form, LOGIN);
    expect(back.toJS()).toEqual({ ...LOGIN, password: 'new password', recovery: ['r1', 'typed'] });
  });

  it('takes values and refs as they are, with a placeholder of its own', () => {
    using schema = new Value(SCHEMA);
    using doc = new Value({ inner: { user: 'ana', token: '*' } });
    using back = unredact(schema, doc.asMap().get('inner'), LOGIN, '*');
    expect(back.toJS()).toEqual({ user: 'ana', token: 'tok-9f' });
  });

  it('refuses a placeholder with nothing stored, and a schema that is not a map', () => {
    const form = { user: 'ana', recovery: ['[redacted]', '[redacted]', '[redacted]'] };
    expect(() => unredact(SCHEMA, form, LOGIN)).toThrow(BadValue);
    expect(() => unredact(5, form, LOGIN)).toThrow(WrongKind);
  });
});
