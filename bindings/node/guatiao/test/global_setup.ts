// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Builds the suite's C libraries once, before any test file runs, so no
// test's budget carries a compile: the first C compile on a fresh Windows
// runner can take a minute, and a synchronous one also stops the event loop.
// Every directory the run makes lives under one root, removed when the run
// ends: the workers have exited by then, so no library is still mapped.

import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

import type { TestProject } from 'vitest/node';

import { buildCLibraries, type CLibraries } from './c_build.js';

declare module 'vitest' {
  export interface ProvidedContext {
    cLibraries: CLibraries | null;
    scratchRoot: string;
  }
}

export default function setup(project: TestProject): () => void {
  const root = mkdtempSync(path.join(tmpdir(), 'guatiao-node-'));
  project.provide('scratchRoot', root);
  project.provide('cLibraries', buildCLibraries(path.join(root, 'c')));
  return () => {
    rmSync(root, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  };
}
