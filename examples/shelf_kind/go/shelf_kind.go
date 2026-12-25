// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Package shelfkind holds the shelf kinds of include/shelf_kind.h for Go,
// at generation 1: the kinds as they grew, each with a slot appended
// after it was born. guatiao-kind reads the kinds' description
// (include/shelf_kind.kinds.json) and these interfaces and writes the rest
// (guatiao_kinds.go, .h, .c). A slot added later is optional, declared in
// an interface of its own whose method says the generation it came in
// (//guatiao:since 1). A table built before the kind grew lacks it:
// Has answers no and a call answers guatiao.ErrUnsupported, and
// Generations says how many of the kind's generations the table declares.
package shelfkind

//go:generate go run github.com/Boriken-Dev/guatiao/bindings/go/guatiao/cmd/guatiao-kind -description ../include/shelf_kind.kinds.json

// Shelf is a shelf of items: shelf_vtable.
//
//guatiao:kind shelf
type Shelf interface {
	// Count is how many kinds of item it holds.
	Count() (uint64, error)
	// Pack packs two of each item into the basket the caller hands over,
	// which it owns from the call on, answering how many went in.
	Pack(basket Basket) (uint64, error)
}

// Capacitor is shelf_vtable.capacity, of generation 1.
type Capacitor interface {
	// Capacity is how many items it has room for.
	//
	//guatiao:since 1
	Capacity() (uint64, error)
}

// Basket is where a shelf puts what it packs: basket_vtable, implemented
// by the host and handed over.
//
//guatiao:kind basket
type Basket interface {
	// Put puts one item in.
	Put(item string) error
	Destroy() error
}

// ManyPutter is basket_vtable.put_many, of generation 1.
type ManyPutter interface {
	// PutMany puts times of one item in at once.
	//
	//guatiao:since 1
	PutMany(item string, times uint64) error
}
