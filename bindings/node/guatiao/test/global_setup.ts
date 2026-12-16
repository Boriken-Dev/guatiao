// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Builds the suite's C libraries once, before any test file runs, so no
// test's budget carries a compile: the first C compile on a fresh Windows
// runner can take a minute, and a synchronous one also stops the event loop.
// Every directory the run makes lives under one root, removed when the run
// ends: the workers have exited by then, so no library is still mapped.

import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

import type { TestProject } from 'vitest/node';

import { buildCLibraries, type CLibraries } from './c_build.js';

declare module 'vitest' {
  export interface ProvidedContext {
    cLibraries: CLibraries | null;
    scratchRoot: string;
  }
}

// Under the checkout's `target/`, not the system temp: verified loading
// refuses a copy directory another account can write to, and the system
// temp may grant that.
const SCRATCH_PARENT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..', '..', '..', 'target', 'tmp', 'node-tests');

export default function setup(project: TestProject): () => void {
  mkdirSync(SCRATCH_PARENT, { recursive: true });
  const root = mkdtempSync(path.join(SCRATCH_PARENT, 'run-'));
  project.provide('scratchRoot', root);
  project.provide('cLibraries', buildCLibraries(path.join(root, 'c')));
  return () => {
    rmSync(root, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  };
}
