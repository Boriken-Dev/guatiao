// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package guatiao

import (
	"bytes"
	"runtime"
	"sync"
	"sync/atomic"
	"unsafe"

	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao/internal/native"
)

const sensitiveDisplay = "[sensitive]"

var wipingAlloc = sync.OnceValues(func() (unsafe.Pointer, error) {
	if err := Load(); err != nil {
		return nil, err
	}
	alloc := native.Calloc(native.SizeAlloc)
	if err := check(native.AllocWiping(alloc), "getting the wiping allocator"); err != nil {
		native.Free(alloc)
		return nil, err
	}
	return alloc, nil
})

// AllocWipes is the bit of an allocator's `flags` that claims its free
// overwrites every block before releasing it: a tree built in such an
// allocator is sensitive in every copy of the library. An allocator
// handed to InAllocator may set it.
const AllocWipes = native.AllocWipes

// WipingAlloc returns the library's wiping allocator for use with
// InAllocator, or the error opening the library or obtaining the allocator.
// The allocator lives for the process and overwrites blocks it releases.
func WipingAlloc() (unsafe.Pointer, error) { return wipingAlloc() }

// valueAccess protects a reveal from reentrant writes. Concurrent reads
// may reveal together. Lending and other mutations require exclusive use.
type valueAccess struct {
	reading atomic.Int32
	lender  *Call
}

func (a *valueAccess) checkWrite() error {
	if a.reading.Load() != 0 {
		return &Error{Status: Busy, Message: "the value has an active read"}
	}
	if a.lender != nil {
		return &Error{Status: Busy, Message: "the value is lent for a call"}
	}
	return nil
}

// IsSensitive reports whether any buffer in the node's tree lives in
// this library's wiping allocator. It is false for an absent or closed view.
func (r Ref) IsSensitive() bool {
	defer runtime.KeepAlive(r.o)
	node, _ := r.node()
	return native.ValueIsSensitive(node)
}

// String displays the node for diagnostics, with [sensitive] for a tree
// containing any buffer in this library's wiping allocator.
func (r Ref) String() string {
	defer runtime.KeepAlive(r.o)
	node, err := r.node()
	if err != nil {
		return "[closed]"
	}
	if native.Tag(node) == native.TagAbsent {
		return "absent"
	}
	if native.ValueIsSensitive(node) {
		return sensitiveDisplay
	}
	alloc, err := coreAlloc()
	if err != nil {
		return "[unavailable]"
	}
	out := native.Calloc(native.SizeValue)
	defer freeRoot(out)
	if native.ValueDisplay(node, alloc, out) != native.OK {
		return "[unavailable]"
	}
	return native.TextOf(out)
}

// GoString uses the same display for Go-syntax formatting.
func (r Ref) GoString() string { return r.String() }

// RevealedBytes is a read-only view of a string, number or byte node's own
// memory, valid only inside the Reveal callback that received it. It has
// no method that returns or writes the underlying slice, so nothing can
// keep the memory or change it. Any method called after the callback has
// returned panics.
type RevealedBytes struct {
	ptr  unsafe.Pointer
	n    int
	live atomic.Bool
}

func (b *RevealedBytes) view() []byte {
	if !b.live.Load() {
		panic("guatiao: a RevealedBytes was used after its Reveal callback returned")
	}
	if b.n == 0 {
		return nil
	}
	return unsafe.Slice((*byte)(b.ptr), b.n)
}

// Len is the number of bytes.
func (b *RevealedBytes) Len() int {
	b.view()
	return b.n
}

// At is the byte at index i; it panics for an index out of range.
func (b *RevealedBytes) At(i int) byte { return b.view()[i] }

// CopyTo copies the leading bytes into dst and returns how many it copied,
// as the built-in copy does.
func (b *RevealedBytes) CopyTo(dst []byte) int { return copy(dst, b.view()) }

// Equal reports whether the bytes equal other, without copying them.
func (b *RevealedBytes) Equal(other []byte) bool { return bytes.Equal(b.view(), other) }

// Reveal calls read with a read-only view of a string, number or byte
// node's own memory. The view is valid until read returns, even if read
// panics; using it later panics. Other tags return ErrWrongKind. A tree
// lent out by this owner returns ErrBusy. The source of a borrowed view
// must stay valid throughout read.
func (r Ref) Reveal(read func(*RevealedBytes)) error {
	defer runtime.KeepAlive(r.o)
	node, err := r.requireNode()
	if err != nil {
		return err
	}
	switch native.Tag(node) {
	case native.TagString, native.TagNumber, native.TagBytes:
	default:
		return &Error{Status: WrongKind, Message: "reveal needs text, a number or bytes"}
	}
	access := r.o.access()
	if access.lender != nil {
		return &Error{Status: Busy, Message: "the value is lent for a call"}
	}
	access.reading.Add(1)
	defer access.reading.Add(-1)
	payload := native.Payload(node)
	view := &RevealedBytes{ptr: native.OwnedPtr(payload), n: int(native.OwnedLen(payload))}
	view.live.Store(true)
	defer view.live.Store(false)
	read(view)
	return nil
}

// Wipe overwrites owned bytes in any allocator and closes the value.
// It returns ErrBusy while the tree is revealed or in use by a call.
// Wipe does nothing once the value is closed.
func (v *Value) Wipe() error {
	if v.Closed() {
		return nil
	}
	if err := v.o.access().checkWrite(); err != nil {
		return err
	}
	if err := check(native.ValueWipe(v.o.node), "wiping the value"); err != nil {
		return err
	}
	return v.Close()
}

// Redact is a copy of value, as a Value to close, with every field
// schema marks secret (x-sensitive or writeOnly) replaced by placeholder,
// at any depth; whatever the schema does not describe is hidden too.
// Local $refs are followed. ErrWrongKind for a schema that is not a map.
// schema and value are Values, views or plain data.
func Redact(schema, value any, placeholder string) (*Value, error) {
	lib, err := core()
	if err != nil {
		return nil, err
	}
	var out *Value
	err = withNodes([]any{schema, value}, func(nodes []unsafe.Pointer) error {
		root := native.Calloc(native.SizeValue)
		if err := check(native.SchemaRedact(nodes[0], nodes[1], placeholder, lib.Alloc(), root), ""); err != nil {
			native.ValueFree(root)
			native.Free(root)
			return err
		}
		out = adopt(root, lib.Alloc())
		return nil
	})
	return out, err
}

// Unredact is submitted with the secrets a form left untouched put back
// from stored, as a Value to close, unless a destination that binds one
// changed.
//
// A schema with no x-destination protects nothing: whoever may submit the
// form sends the stored password to a host of their choosing. Mark each
// host, port and address.
//
// It is the write-back half of Redact. Every secret position (exactly
// those Redact replaces, whatever the schema does not describe included)
// holding placeholder takes the value at the same position in stored; a
// secret holding anything else is kept as typed, and everything else is
// kept as submitted. Redact then Unredact with the form unchanged returns
// stored. Local $refs are followed.
//
// Positions pair by object key and by the arm a variant selects; a list's
// elements by the field their schema marks x-identity. With no such field
// they pair by content: an element as redaction shows it, so no secret
// counts, an undeclared key not counting, and a declared key left out, null
// or empty, or holding its default being one and the same. A content one
// element of each list has pairs them wherever they stand; one several have
// pairs each with its own place, only when those places are the same in
// both lists, not counting an added one that holds no placeholder; then one
// element left over on each side, at one place, pairs. Anything else pairs
// with nothing and is refused: two entries edited in one call, or one moved
// and edited.
//
// The error is a *SecretsRefused, which errors.Is matches against
// ErrBadValue, naming every placeholder that is refused: one bound by a
// field marked x-destination that changed, appeared or was taken out, and
// one stored has nothing for (a key it lacks, an element that pairs with
// nothing, another arm). ErrBadValue alone is a tree nested too deep,
// ErrWrongKind a schema that is not a map. schema, submitted and stored
// are Values, views or plain data.
func Unredact(schema, submitted, stored any, placeholder string) (*Value, error) {
	lib, err := core()
	if err != nil {
		return nil, err
	}
	var out *Value
	err = withNodes([]any{schema, submitted, stored}, func(nodes []unsafe.Pointer) error {
		root, refused := native.Calloc(native.SizeValue), native.Calloc(native.SizeValue)
		status := native.SchemaUnredact(nodes[0], nodes[1], nodes[2], placeholder, lib.Alloc(), root, refused)
		list := adopt(refused, lib.Alloc())
		defer list.Close()
		if status != native.OK {
			native.ValueFree(root)
			native.Free(root)
			if native.Tag(refused) != native.TagList {
				return check(status, "")
			}
			bounds, err := readBounds(list)
			if err != nil {
				return err
			}
			return &SecretsRefused{Refused: bounds}
		}
		out = adopt(root, lib.Alloc())
		return nil
	})
	return out, err
}

// DestinationsChanged is every secret of submitted that a changed
// destination binds, in the document's order: what Unredact refuses by,
// refusing nothing. It is for a host that lets some people keep a secret on
// a change, restores secrets its own way, or keeps them apart from the
// settings.
//
// Listed are each secret a changed destination binds, typed new or left as
// placeholder; each value marked x-secret-name one binds, and each such
// name that changed itself (its By is then its own path); and each
// placeholder nothing is stored for, with a nil By. An empty list means
// Unredact refuses nothing. Paths only, never a value. ErrWrongKind for a
// schema that is not a map. schema, submitted and stored are Values, views
// or plain data.
func DestinationsChanged(schema, submitted, stored any, placeholder string) ([]Bound, error) {
	lib, err := core()
	if err != nil {
		return nil, err
	}
	var changed []Bound
	err = withNodes([]any{schema, submitted, stored}, func(nodes []unsafe.Pointer) error {
		root := native.Calloc(native.SizeValue)
		status := native.SchemaDestinationsChanged(nodes[0], nodes[1], nodes[2], placeholder, lib.Alloc(), root)
		list := adopt(root, lib.Alloc())
		defer list.Close()
		if err := check(status, ""); err != nil {
			return err
		}
		changed, err = readBounds(list)
		return err
	})
	return changed, err
}

// SecretPlaces is where the secrets of value stand: every place Redact
// replaces, in the document's order, as a SecretPlace each. It is for a host
// that keeps secrets apart from its settings.
//
// Key is the path (relays[0].key), empty for the whole value; Declared is
// true where the schema marks a secret and false where nothing describes the
// value (a key it does not declare, a value no arm takes, a map or a list
// where a scalar is named), which the host may decide by a rule of its own. A
// place is listed whatever it holds, a null included; a secret that is a map
// or a list is one place. Paths and flags only, never a value. Local $refs
// are followed. ErrWrongKind for a schema that is not a map, ErrBadValue for a
// tree nested too deep. schema and value are Values, views or plain data.
func SecretPlaces(schema, value any) ([]SecretPlace, error) {
	lib, err := core()
	if err != nil {
		return nil, err
	}
	places := []SecretPlace{}
	err = withNodes([]any{schema, value}, func(nodes []unsafe.Pointer) error {
		root := native.Calloc(native.SizeValue)
		status := native.SchemaSecretPlaces(nodes[0], nodes[1], lib.Alloc(), root)
		list := adopt(root, lib.Alloc())
		defer list.Close()
		if err := check(status, ""); err != nil {
			return err
		}
		return list.Decode(&places)
	})
	return places, err
}

// readBounds reads the [{key, by}] a refusal or a comparison wrote.
func readBounds(list *Value) ([]Bound, error) {
	bounds := []Bound{}
	err := list.Decode(&bounds)
	return bounds, err
}
