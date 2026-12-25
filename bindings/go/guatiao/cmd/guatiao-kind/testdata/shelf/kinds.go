// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Package shelf declares the shelf kinds, which grew, as Go interfaces with
// no document behind them: each slot appended after a kind was born is
// optional and marked //guatiao:since on its method. They describe byte for
// byte as the document #[guatiao::kind] writes
// (examples/shelf_kind/include/shelf_kind.kinds.json).
package shelf

// A shelf of items.
//
//guatiao:kind shelf
//guatiao:optional Capacitor
type Shelf interface {
	// How many kinds of item it holds.
	//
	//guatiao:infallible
	Count() (uint64, error)
	// Packs two of each item into the basket the caller hands over,
	// answering how many went in.
	Pack(basket Basket) (uint64, error)
}

type Capacitor interface {
	// How many items it has room for. A shelf built before the kind grew
	// has no slot for it, and this body answers 0, which is no answer:
	// ask `has_slot(ShelfSlot::Capacity)` first.
	//
	//guatiao:since 1
	//guatiao:infallible
	Capacity() (uint64, error)
}

// Where a shelf puts what it packs: implemented by the HOST and handed
// over, the library owning it from the call on.
//
//guatiao:kind basket
//guatiao:optional ManyPutter
type Basket interface {
	// One item, put in.
	Put(item string) error
	Destroy() error
}

type ManyPutter interface {
	// `times` of one item, put in at once. A basket built before the kind
	// grew has no slot for it, and this body puts them in one at a time.
	//
	//guatiao:since 1
	PutMany(item string, times uint64) error
}
