// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A registry's verified loading through the binding's own callback: a
// check over the exact bytes, refusing and accepting, and the race probe.

import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';

import { beforeEach, describe, expect, it } from 'vitest';

import { BadValue, type Checked, Registry } from '../src/index.js';
import { verifyStatesLive } from '../src/verify.js';
import { libraryFilename } from '../src/native.js';
import { cLibraries, scratch } from './native.js';
import { REPO } from './setup.js';

const libs = cLibraries();
const compiled = libs !== null;

const digestOf = (file: string): string => `sha256:${createHash('sha256').update(readFileSync(file)).digest('hex')}`;

/** The ids whose initialiser ran, in order. */
function ran(): string[] {
  return existsSync(libs!.markerFile) ? readFileSync(libs!.markerFile, 'utf8').split(/\s+/).filter(Boolean) : [];
}

/** The checked marker library copied to `library` in a directory of its own. */
function library(name: string): { dir: string; file: string } {
  const dir = scratch(name);
  const file = path.join(dir, libraryFilename('library'));
  copyFileSync(libs!.markerChecked, file);
  return { dir, file };
}

describe.skipIf(!compiled)('Registry.setVerify', () => {
  beforeEach(() => {
    rmSync(libs!.markerFile, { force: true });
  });

  it('refuses a C greeter its check does not accept, and loads nothing', () => {
    const file = path.join(libs!.greeterDir, libraryFilename('c_greeter'));
    const seen: Checked[] = [];
    using reg = new Registry('node-verify-refuse', '1.0');
    reg.setVerify((c) => {
      seen.push(c);
      throw new Error('c_greeter is not pinned');
    });
    const report = reg.loadFile(file) as { failed: string; digest: string };
    expect(report.failed).toContain('c_greeter is not pinned');
    expect(report.digest).toBe(digestOf(file));
    expect(reg.libraries()).toEqual([]);
    expect(seen.map((c) => c.role)).toEqual(['library']);
    expect(Buffer.from(seen[0]!.data).equals(readFileSync(file))).toBe(true);
    expect(seen[0]!.digest).toBe(digestOf(file));
    expect(path.basename(seen[0]!.path)).toBe(libraryFilename('c_greeter'));
  });

  it('loads a C greeter its check accepts, and the report says so', () => {
    const file = path.join(libs!.greeterDir, libraryFilename('c_greeter'));
    using reg = new Registry('node-verify-accept', '1.0');
    reg.setVerify(() => true);
    const report = reg.loadFile(file) as { loaded: { verified: { digest: string; allowances: string[] } } };
    expect(report.loaded.verified.digest).toBe(digestOf(file));
    expect(report.loaded.verified.allowances).toEqual([]);
    expect(reg.providers('greeter').length).toBeGreaterThan(0);
  });

  it('maps the checked bytes when the check replaces the file (the race probe)', () => {
    const { dir, file } = library('verify-race');
    const checkedBytes = readFileSync(file);
    const replacement = readFileSync(libs!.markerSwapped);
    const shown: Buffer[] = [];
    using reg = new Registry('node-verify-race', '1.0');
    reg.setVerify(
      (c) => {
        shown.push(Buffer.from(c.data));
        // A copy is never held, so the swap succeeds on every platform.
        writeFileSync(c.path, replacement);
        return true;
      },
      { placement: 'copy', dir: path.join(dir, 'copies') },
    );
    const report = reg.loadFile(file) as { loaded: { id: string; verified: { copy: string } } };
    expect(report.loaded.id).toBe('verified_checked');
    expect(readFileSync(report.loaded.verified.copy).equals(checkedBytes)).toBe(true);
    expect(shown).toHaveLength(1);
    expect(shown[0]!.equals(checkedBytes)).toBe(true);
    expect(readFileSync(file).equals(replacement)).toBe(true);
    expect(ran()).toEqual(['verified_checked']);
  });

  it('maps the replacement when nothing checks (the control)', () => {
    const { file } = library('verify-control');
    writeFileSync(file, readFileSync(libs!.markerSwapped));
    using reg = new Registry('node-verify-control', '1.0');
    const report = reg.loadFile(file) as { loaded: { id: string; verified?: unknown } };
    expect(report.loaded.id).toBe('verified_swapped');
    expect(report.loaded.verified).toBeUndefined();
    expect(ran()).toEqual(['verified_swapped']);
  });

  it('never runs a refused library, and runs an accepted one', () => {
    const { file } = library('verify-marker');
    using reg = new Registry('node-verify-marker', '1.0');
    reg.setVerify(() => false);
    expect(reg.loadFile(file)).toHaveProperty('failed');
    expect(ran()).toEqual([]);
    reg.setVerify(() => {
      throw new BadValue('bad bytes');
    });
    expect((reg.loadFile(file) as { failed: string }).failed).toContain('bad bytes');
    expect(ran()).toEqual([]);
    reg.setVerify(() => true);
    expect((reg.loadFile(file) as { loaded: { id: string } }).loaded.id).toBe('verified_checked');
    expect(ran()).toEqual(['verified_checked']);
    reg.setVerify(null);
  });

  it('refuses a setting the core cannot take, and changes nothing', () => {
    using reg = new Registry('node-verify-bad', '1.0');
    const before = verifyStatesLive();
    const accept = (): boolean => true;
    expect(() => reg.setVerify(accept, { allow: ['everything' as never] })).toThrow(BadValue);
    expect(() => reg.setVerify(accept, { placement: 'copy' })).toThrow(BadValue);
    expect(() => reg.setVerify(accept, { placement: 'nowhere' as never })).toThrow(BadValue);
    expect(verifyStatesLive()).toBe(before);
  });

  it('frees the callback state when the setting is replaced and when the registry is released', () => {
    const before = verifyStatesLive();
    const reg = new Registry('node-verify-release', '1.0');
    reg.setVerify(() => true);
    reg.setVerify(() => true);
    expect(verifyStatesLive() - before).toBe(1);
    reg[Symbol.dispose]();
    expect(verifyStatesLive() - before).toBe(0);
  });
});

describe.skipIf(!compiled)('a check accepts only true', () => {
  const answers: [string, unknown, string][] = [
    ['nothing', undefined, 'undefined'],
    ['null', null, 'null'],
    ['zero', 0, '0'],
    ['one', 1, '1'],
    ['a string', 'true', '"true"'],
    ['an object', {}, 'an object'],
    ['false', false, 'false'],
  ];

  for (const [name, answer, words] of answers) {
    it(`refuses ${name}, naming it, and loads nothing`, () => {
      const file = path.join(libs!.greeterDir, libraryFilename('c_greeter'));
      using reg = new Registry('node-verify-answer', '1.0');
      reg.setVerify((() => answer) as never);
      const report = reg.loadFile(file) as { failed: string };
      expect(report.failed).toContain("the host's check answered");
      expect(report.failed).toContain(words);
      expect(report.failed).toContain('not true');
      expect(reg.libraries()).toEqual([]);
    });
  }

  it('loads on true', () => {
    const file = path.join(libs!.greeterDir, libraryFilename('c_greeter'));
    using reg = new Registry('node-verify-true', '1.0');
    reg.setVerify(() => true);
    expect(reg.loadFile(file)).toHaveProperty('loaded');
  });
});

const rhaiSource =
  process.env.GUATIAO_RHAI_SOURCE ??
  path.join(REPO, 'crates', 'guatiao-source-rhai', 'target', 'debug', libraryFilename('guatiao_source_rhai'));
const rhaiBuilt = existsSync(rhaiSource);
if (!rhaiBuilt) console.log(`verify.test.ts: no guatiao-source-rhai build at ${rhaiSource}; the engine-thread test is skipped`);

describe.skipIf(!compiled || !rhaiBuilt)('a check and a source that reads on its own thread', () => {
  it('refuses the library in words, never shows the script, and neither aborts nor hangs', () => {
    const shown: string[] = [];
    using reg = new Registry('node-verify-rhai', '1.0');
    reg.setVerify((c) => {
      shown.push(path.basename(c.path));
      return true;
    });
    const config = {
      dirs: [path.join(REPO, 'examples', 'rhai_provider')],
      kinds: [path.join(REPO, 'examples', 'greeter_kind', 'include', 'greeter_kind.kinds.json')],
    };
    let words = '';
    try {
      reg.addSourceFile(rhaiSource, config);
      const changed = reg.refresh();
      expect(changed.loaded).toEqual([]);
      words = JSON.stringify(changed.refused);
    } catch (e) {
      words = e instanceof Error ? e.message : String(e);
    }
    expect(words).toContain('own thread');
    expect(shown).not.toContain('rhai_greeter.rhai');
    expect(reg.libraries()).toEqual([]);
  });
});
