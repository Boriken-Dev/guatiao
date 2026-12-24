// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The map `guatiao_schema_validate` writes for a refused value, against
// the shared vectors every implementation reads: `key`, `expected`, and
// the `keyword` that refused with its `limit`.

import path from 'node:path';

import { describe, expect, it } from 'vitest';

import { SIZE } from '../src/abi.js';
import * as n from '../src/native.js';
import { Status } from '../src/status.js';
import { adopt, withNodes } from '../src/value.js';
import { REPO, readText } from './helpers.js';

interface Case {
  name: string;
  schema: unknown;
  value: unknown;
  refusal: Record<string, unknown> | null;
}

const CASES = (
  JSON.parse(readText(path.join(REPO, 'crates', 'guatiao', 'tests', 'vectors', 'refusals.json'))) as {
    cases: Case[];
  }
).cases;

/** `null` when accepted, else the refusal map as plain data. */
function refusal(schema: unknown, value: unknown): Record<string, unknown> | null {
  return withNodes([schema, value], ([s, v]) => {
    const lib = n.core();
    const out = n.alloc(SIZE.value);
    const status = lib.fn.guatiao_schema_validate!(s, v, lib.alloc, out);
    if (status === Status.OK) {
      n.release(out);
      return null;
    }
    expect(status).toBe(Status.ERR_BAD_VALUE);
    const detail = adopt(out, lib.alloc);
    try {
      return detail.toJS() as Record<string, unknown>;
    } finally {
      detail.close();
    }
  });
}

describe('a refusal names its keyword and limit', () => {
  it('reads the vectors', () => {
    expect(CASES.length).toBeGreaterThanOrEqual(30);
  });

  it.each(CASES.map((c) => [c.name, c] as const))('%s', (_, c) => {
    const got = refusal(c.schema, c.value);
    if (c.refusal === null) {
      expect(got).toBeNull();
      return;
    }
    expect(got).not.toBeNull();
    expect(typeof got!.message).toBe('string');
    delete got!.message;
    expect(got).toStrictEqual(c.refusal);
  });
});
