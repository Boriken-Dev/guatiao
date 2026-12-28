// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Writes web/wire.mjs and web/wire.d.mts, the compiler's output of src/tape.ts
// for a page with no build step: `npm run web`. An argument names another
// directory to write them into.

import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const PACKAGE = fileURLToPath(new URL('../', import.meta.url));
const HEADER = '// Generated from src/tape.ts by `npm run web`: do not edit.\n';
/** What the compiler writes, and the name it is committed under. */
const FILES = { 'tape.js': 'wire.mjs', 'tape.d.ts': 'wire.d.mts' };

/** A file's text with LF line ends. */
const read = (file) => readFileSync(file, 'utf8').replaceAll('\r\n', '\n');
// The source's licence notice: the compiler leaves it out of declarations.
const [notice] = /^(?:\/\/.*\n)+/.exec(read(path.join(PACKAGE, 'src', 'tape.ts')));

const compiler = createRequire(import.meta.url).resolve('typescript/package.json');
const tsc = path.join(path.dirname(compiler), 'bin', 'tsc');
const into = path.resolve(process.argv[2] ?? path.join(PACKAGE, 'web'));
const built = mkdtempSync(path.join(tmpdir(), 'guatiao-web-'));
try {
  const config = path.join(PACKAGE, 'tsconfig.web.json');
  const run = spawnSync(process.execPath, [tsc, '-p', config, '--outDir', built], { encoding: 'utf8' });
  if (run.status !== 0) throw new Error(`tsc failed:\n${run.stdout}${run.stderr}`);
  mkdirSync(into, { recursive: true });
  for (const [from, to] of Object.entries(FILES)) {
    const text = read(path.join(built, from));
    writeFileSync(path.join(into, to), HEADER + (text.startsWith(notice) ? text : notice + text));
  }
} finally {
  rmSync(built, { recursive: true, force: true });
}
