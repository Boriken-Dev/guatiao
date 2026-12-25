// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Command guatiao-kind writes the Go glue of a package's guatiao kinds:
// for each interface marked
//
//	//guatiao:kind <kind name> <C table name>
//
// a descriptor (<Interface>Kind, a *guatiao.Kind), a remote
// (<Interface>Remote, implementing the interface and every optional one),
// and the cgo that calls a table of the kind and serves one over Go
// values. The kinds' description says what each slot takes
// (`-description`, the <crate>.kinds.json a kind crate commits, from the
// package's directory), or their C header does (`-header`); the
// interfaces say how Go spells it. Run it with go generate:
//
//	//go:generate go run github.com/Boriken-Dev/guatiao/bindings/go/guatiao/cmd/guatiao-kind -description ../include/greeter_kind.kinds.json
//
// The C table name in the marker is needed only with -header; without
// it, it is <kind name>_vtable.
//
// A kind born in Go has no document to read: with -document instead, the
// interfaces are read into the document, which is written there (from the
// package's directory), and the glue from it. What a Go type cannot say is
// said by a directive in a doc comment: on the kind's interface
// //guatiao:optional (the interfaces of optional slots that follow its
// methods, in table order) and //guatiao:floorhash; on a method
// //guatiao:optional (those that come before it), //guatiao:infallible,
// //guatiao:lent, //guatiao:taken, //guatiao:nullable and //guatiao:mut
// (naming arguments), //guatiao:sensitive (optionally naming the answer
// shape value, map, list or text), and //guatiao:since <n> on the method
// of an optional slot a kind that grew appended in generation n (the
// document then carries the slot's since and the kind's generations,
// hashed by the library):
//
//	//go:generate go run github.com/Boriken-Dev/guatiao/bindings/go/guatiao/cmd/guatiao-kind -document ../include/tally_kind.kinds.json
//
// The guatiao library reads every kind -document describes or
// -description is given, refusing what no kind may declare, and computes a
// described kind's floor hash unless //guatiao:floorhash pins it: both need
// it found as the package finds it (GUATIAO_LIBRARY).
//
// A kind's interface holds its required slots, an object kind's its
// Destroy (the destroy slot) too; each optional slot is a method of an
// interface of its own in the package. No slot's method is named as one of
// guatiao.Remote's (Begin, Destroy, Destroyed, Generations, Has, Kind, Table). A slot's Go method is its C name
// in CamelCase (greet_into is GreetInto) and returns an error last. It
// writes guatiao_kinds.go, guatiao_kinds.h and guatiao_kinds.c beside the
// package's sources; -check writes nothing and fails when they are not
// what it would write.
//
// A kind that grew (a description whose later slots say since, a header
// whose later generations start with a <kind>_generation_<n> word) has
// each later slot in an optional interface, never in the kind's own: a
// table built before the slot existed has no place for it. The descriptor
// carries each generation's hash, so a table served from Go fills every
// generation's word, and a remote reads a table at any generation.
package main

import (
	"flag"
	"fmt"
	"os"
)

func main() {
	header := flag.String("header", "", "the kinds' C header, from the package's directory")
	description := flag.String("description", "", "the kinds' description document, from the package's directory")
	document := flag.String("document", "", "where to write the document of kinds born in Go, from the package's directory")
	dir := flag.String("dir", ".", "the package's directory")
	out := flag.String("o", "guatiao_kinds", "the base name of what is written")
	check := flag.Bool("check", false, "write nothing; fail when what is there is not what would be written")
	flag.Parse()
	given := 0
	for _, s := range []string{*header, *description, *document} {
		if s != "" {
			given++
		}
	}
	if given != 1 {
		fmt.Fprintln(os.Stderr, "guatiao-kind: -description names the kinds' document, -header their C header, "+
			"or -document where to write the document of kinds born in Go: one of them")
		os.Exit(2)
	}
	var err error
	switch {
	case *document != "":
		err = runBorn(*dir, *document, *out, *check)
	case *description != "":
		err = run(*dir, *description, *out, *check)
	default:
		err = run(*dir, *header, *out, *check)
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, "guatiao-kind:", err)
		os.Exit(1)
	}
}
