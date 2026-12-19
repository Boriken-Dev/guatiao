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
// from stored, as a Value to close: the write-back half of Redact. Every
// secret position (exactly those Redact replaces, whatever the schema does
// not describe included) holding placeholder takes the value at the same
// position in stored; a secret holding anything else is kept as typed, and
// everything else is kept as submitted. Positions pair by object key, by
// list index and by the arm a variant selects. Redact then Unredact with
// the form unchanged returns stored. Local $refs are followed.
// ErrBadValue for a placeholder at a secret position stored has no value
// for, ErrWrongKind for a schema that is not a map. schema, submitted and
// stored are Values, views or plain data.
func Unredact(schema, submitted, stored any, placeholder string) (*Value, error) {
	lib, err := core()
	if err != nil {
		return nil, err
	}
	var out *Value
	err = withNodes([]any{schema, submitted, stored}, func(nodes []unsafe.Pointer) error {
		root := native.Calloc(native.SizeValue)
		if err := check(native.SchemaUnredact(nodes[0], nodes[1], nodes[2], placeholder, lib.Alloc(), root), ""); err != nil {
			native.ValueFree(root)
			native.Free(root)
			return err
		}
		out = adopt(root, lib.Alloc())
		return nil
	})
	return out, err
}
