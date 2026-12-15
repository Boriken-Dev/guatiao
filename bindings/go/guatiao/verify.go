// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package guatiao

import (
	"encoding/hex"
	"errors"
	"fmt"
	"runtime/cgo"
	"sync/atomic"
	"unsafe"

	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao/internal/native"
)

// Role is why a file is shown to a check.
type Role uint32

const (
	// RoleLibrary is a library the registry maps.
	RoleLibrary Role = 0
	// RoleSource is a source file.
	RoleSource Role = 1
	// RoleImport is a library a file imports that the registry maps first
	// on Windows, from a source file's import_dirs or the import search.
	RoleImport Role = 2
	// RoleFile is one of a library's own files a source reads.
	RoleFile Role = 3
)

// Placement is where a verified file is mapped from.
type Placement uint32

const (
	// PlacementHeld maps the file itself, held so nothing replaces it.
	PlacementHeld Placement = 0
	// PlacementCopy maps a copy of the checked bytes kept in Verify.Dir.
	PlacementCopy Placement = 1
)

// Allowance is a bit of what a host lets a verified load do without
// rather than refuse; a load that did says so in its report's "allowances".
type Allowance uint32

const (
	// AllowSharedCopyDir takes a copy directory another user can write.
	AllowSharedCopyDir Allowance = 1
	// AllowUnheld takes a file another handle has open for writing.
	AllowUnheld Allowance = 2
	// AllowCopyByPath maps a copy reopened by its path.
	AllowCopyByPath Allowance = 4
	// AllowChangedDeclaration takes a scanned file whose declaration
	// changed inside the check.
	AllowChangedDeclaration Allowance = 8
)

// Checked is what a check is shown: the file's path, exactly the bytes
// that will be mapped or interpreted, and their SHA-256.
type Checked struct {
	Role   Role
	Path   string
	Data   []byte
	SHA256 [32]byte
}

// Digest is "sha256:" and the hex of SHA256, as a load report names it.
func (c Checked) Digest() string { return "sha256:" + hex.EncodeToString(c.SHA256[:]) }

// Check is a host's check: nil accepts the file; any other error refuses
// it and nothing of the file is mapped or run. An *Error keeps its
// status; any other error is CheckRefused with its text.
type Check func(Checked) error

// Verify is a registry's verified loading.
type Verify struct {
	// Check is shown every file the registry opens from now on. It may
	// run on any thread, two at once: a script source reads its
	// library's files on its engine's own thread, a provider call may
	// load on its caller's. What it uses must stay valid until the
	// registry releases the setting, which can come after SetVerify or
	// Close returned. A check that calls its own registry is answered
	// ErrBusy.
	Check Check
	// Placement says where the checked bytes are mapped from.
	Placement Placement
	// Allow is the allowances a load may use.
	Allow Allowance
	// Dir is the copy directory, for PlacementCopy.
	Dir string
}

// verifying is the state one SetVerify leaves in the core: its handle is
// the context the C slots carry, deleted only when the core releases it
// (after the last check, on whichever thread).
type verifying struct{ check Check }

var live atomic.Int64

func init() {
	native.OnCheck = func(ctx uintptr, checked, errp unsafe.Pointer) (status uint32) {
		state := cgo.Handle(ctx).Value().(*verifying)
		defer func() {
			if r := recover(); r != nil {
				native.WriteProviderError(errp, native.ErrRefused, fmt.Sprint("the check panicked: ", r))
				status = native.ErrRefused
			}
		}()
		role, path, data, sum := native.CheckedView(checked)
		err := state.check(Checked{Role: Role(role), Path: path, Data: data, SHA256: sum})
		if err == nil {
			return native.OK
		}
		var e *Error
		if errors.As(err, &e) && e.Status != OK {
			native.WriteProviderError(errp, uint32(e.Status), e.Message)
			return uint32(e.Status)
		}
		native.WriteProviderError(errp, native.ErrRefused, err.Error())
		return native.ErrRefused
	}
	native.OnRelease = func(ctx uintptr) {
		cgo.Handle(ctx).Delete()
		live.Add(-1)
	}
}

// SetVerify shows every file the registry opens from now on to v.Check
// before any of it is mapped or run: Load, a scan, a watched directory and
// a source file (RoleLibrary, RoleSource; RoleImport for a library a file
// imports and RoleFile for a source's own file). A refused file maps
// nothing, and its load's report is {"failed": ..., "digest": ...}; an
// accepted library's carries "verified": {"digest", "allowances", "copy"}.
// A nil v stops checking. ErrBadValue for a bad setting (an unknown
// placement or Allow bit, PlacementCopy with no Dir or no Check) and
// ErrUnsupported for a placement this platform does not offer; the
// previous setting stands on an error. Releasing the registry, replacing
// or clearing the setting frees the callback state.
func (r *Registry) SetVerify(v *Verify) error {
	h, err := r.open()
	if err != nil {
		return err
	}
	if v == nil {
		return check(native.RegistryClearVerify(h), "")
	}
	if v.Check == nil {
		return &Error{Status: BadValue, Message: "a verified loading needs a Check"}
	}
	handle := cgo.NewHandle(&verifying{check: v.Check})
	live.Add(1)
	st := native.RegistrySetVerify(h, uint32(v.Placement), uint32(v.Allow), v.Dir, uintptr(handle))
	if st != native.OK {
		// The core keeps nothing and releases nothing on an error.
		handle.Delete()
		live.Add(-1)
	}
	return check(st, "")
}
