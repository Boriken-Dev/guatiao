// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Package keeperkind declares the keeper kind in Go, as an interface:
// guatiao-kind reads it into ../keeper.kinds.json, the kind
// examples/keeper_library serves from Rust, and writes the glue
// (guatiao_kinds.go, .h, .c) from it. `Keep` borrows a value, where a
// caller's nil is a null value; `KeepIf` one that is nullable, where nil
// is no value at all.
package keeperkind

import guatiao "github.com/Boriken-Dev/guatiao/bindings/go/guatiao"

//go:generate go run github.com/Boriken-Dev/guatiao/bindings/go/guatiao/cmd/guatiao-kind -document ../keeper.kinds.json

// Says which value it was lent for the call.
//
//guatiao:kind keeper
type Keeper interface {
	// What it was given, as text.
	Keep(value guatiao.Ref) (string, error)
	// What it was given, as text, or that it was given nothing.
	//
	//guatiao:nullable value
	KeepIf(value guatiao.Ref) (string, error)
}
