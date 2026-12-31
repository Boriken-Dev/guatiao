// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

/**
 * Node.js and TypeScript bindings over the guatiao C ABI.
 *
 * Importing this module touches nothing native: koffi and the guatiao
 * library are loaded on the first call that needs them.
 *
 * @module
 */

export { Status, Tag } from './abi.js';
export {
  AllocFailed,
  BadValue,
  type Bound,
  Busy,
  CheckRefused,
  FloorMismatch,
  Gone,
  GuatiaoError,
  Internal,
  LibraryNotFound,
  MissingSymbol,
  NotFound,
  NullArgument,
  type SecretPlace,
  SecretsRefused,
  Unparsed,
  Unsupported,
  WrongKind,
} from './errors.js';
export { useLibrary } from './native.js';
export {
  type ImportSearch,
  Instance,
  Registry,
  type ProviderTable,
  type RegistrableLibrary,
  type ScanOptions,
} from './registry.js';
export { destinationsChanged, redact, secretPlaces, unredact } from './schema.js';
export type { Check, Checked, Placement, Role, VerifyOptions, Allowance } from './verify.js';
export {
  ListRef,
  MapRef,
  Ref,
  Value,
  wipingAlloc,
  type ReadOptions,
  type RevealedBytes,
  type Step,
  type ValueOptions,
} from './value.js';
