// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package guatiao

import (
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

func (a *valueAccess) checkWrite(lender *Call) error {
	if a.reading.Load() != 0 {
		return &Error{Status: Busy, Message: "the value has an active read"}
	}
	if a.lender != nil && a.lender != lender {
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

// Reveal calls read with a view of a string, number or byte node's own
// memory. Read must neither modify the slice nor use it after returning.
// Other tags return ErrWrongKind. A tree lent out by this owner returns ErrBusy.
// The source of a borrowed view must stay valid throughout read.
func (r Ref) Reveal(read func([]byte)) error {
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
	if n := native.OwnedLen(payload); n != 0 {
		read(unsafe.Slice((*byte)(native.OwnedPtr(payload)), n))
	} else {
		read(nil)
	}
	return nil
}

// Wipe overwrites owned bytes in any allocator and closes the value.
// It returns ErrBusy while the tree is revealed or in use by a call.
// Wipe does nothing once the value is closed.
func (v *Value) Wipe() error {
	if v.Closed() {
		return nil
	}
	if err := v.o.access().checkWrite(nil); err != nil {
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
