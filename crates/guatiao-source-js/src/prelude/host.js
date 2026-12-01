// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// `import ... from 'guatiao/host'`: the providers the host that loaded this
// library has loaded. `providers(kind)` lists them, `get(key)` finds one
// (`NotFound` when none is filed under the key), `bind(view, kind)` calls one
// as a kind. A kind is its name or a kind from `guatiao/kinds`.

const core = globalThis[Symbol.for('guatiao.core')];

const nameOf = (kind) => {
  if (typeof kind === 'string') return kind;
  if (kind !== null && typeof kind === 'object' && typeof kind.name === 'string') return kind.name;
  throw new TypeError('a kind is its name, or a kind from guatiao/kinds');
};

const { providers: list, get: find, bind: attach } = core.host;

export const providers = (kind = '') => list(kind === '' ? '' : nameOf(kind));
export const get = (key) => find(String(key));
export const bind = (view, kind) => attach(view, nameOf(kind));
