// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Every view of native memory is detached before the binding returns. Node
// frees a view by posting to its event loop from the thread that collects
// it, and on Windows a post from V8's background sweeper while the process
// exits aborts it: "Assertion failed: !(handle->flags & UV_HANDLE_CLOSING),
// file src\win\async.c".

import { describe, expect, it } from 'vitest';

import { Value } from '../src/index.js';
import { koffi } from '../src/native.js';

describe('views of native memory', () => {
  it('are detached before the call that made them returns', () => {
    const k = koffi();
    const view = k.view;
    const made: ArrayBuffer[] = [];
    k.view = (ptr: unknown, len: number): ArrayBuffer => {
      const buffer = view(ptr, len);
      made.push(buffer);
      return buffer;
    };
    try {
      using v = new Value({ name: 'ana', tags: ['a', 'bé'], data: new Uint8Array([1, 2, 3]), n: 5 });
      expect(v.toJS()).toEqual({ name: 'ana', tags: ['a', 'bé'], data: new Uint8Array([1, 2, 3]), n: 5 });
      expect(v.asMap().get('name')?.toJS()).toBe('ana');
      v.asMap().set('name', 'bo');
      using copy = v.clone();
      expect(copy.toJS<{ name: string }>().name).toBe('bo');
    } finally {
      k.view = view;
    }
    expect(made.length).toBeGreaterThan(0);
    expect(made.filter((buffer) => !buffer.detached)).toEqual([]);
  });
});
