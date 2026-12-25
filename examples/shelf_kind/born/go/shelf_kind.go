// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Package shelfkindborn holds the shelf kinds of born/include/shelf_kind.h
// for Go, at generation 0: the kinds as they were born, before
// ../../go's generation 1 appended a slot to each. guatiao-kind reads the
// kinds' description (include/shelf_kind.kinds.json) and these interfaces
// and writes the rest (guatiao_kinds.go, .h, .c). A table built after the
// kinds grew is read as far as these know, nothing past it.
package shelfkindborn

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

// Basket is where a shelf puts what it packs: basket_vtable, implemented
// by the host and handed over.
//
//guatiao:kind basket
type Basket interface {
	// Put puts one item in.
	Put(item string) error
	Destroy() error
}
