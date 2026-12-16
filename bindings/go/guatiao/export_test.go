// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package guatiao

import "unsafe"

// RevealedPtr is the address a revealed view reads.
func RevealedPtr(b *RevealedBytes) unsafe.Pointer { return b.ptr }

// VerifyStatesLive is how many verified-loading settings still hold their
// callback state: a registry's setting is one until it is released.
func VerifyStatesLive() int { return int(live.Load()) }
