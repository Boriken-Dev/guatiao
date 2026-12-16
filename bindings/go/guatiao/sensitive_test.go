// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package guatiao_test

import (
	"bytes"
	"errors"
	"fmt"
	"math/big"
	"reflect"
	"runtime"
	"strings"
	"sync"
	"testing"
	"unsafe"

	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao"
	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao/internal/native"
	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao/internal/testvault"
)

func wiping(t *testing.T) guatiao.Option {
	t.Helper()
	alloc, err := guatiao.WipingAlloc()
	if err != nil {
		t.Fatal(err)
	}
	if !native.AllocIsWiping(alloc) {
		t.Fatal("allocator is not wiping")
	}
	return guatiao.InAllocator(alloc)
}

func newSecret(t *testing.T, x any) *guatiao.Value {
	t.Helper()
	v, err := guatiao.NewValue(x, wiping(t))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { v.Close() })
	return v
}

func reveals(t *testing.T, r guatiao.Ref, want string) {
	t.Helper()
	p, err := r.Raw()
	if err != nil {
		t.Fatal(err)
	}
	if err := r.Reveal(func(b *guatiao.RevealedBytes) {
		if !b.Equal([]byte(want)) || b.Len() != len(want) {
			t.Fatal("wrong bytes or length")
		}
		if got := guatiao.RevealedPtr(b); len(want) != 0 && got != native.OwnedPtr(native.Payload(p)) {
			t.Fatal("the view is on a copy")
		}
	}); err != nil {
		t.Fatal(err)
	}
}

func TestSensitiveValuesDisplayAndReveal(t *testing.T) {
	v := newSecret(t, map[string]any{"name": "private", "count": guatiao.Number("1.10"), "raw": []byte{0, 255}, "empty": ""})
	for _, x := range []any{v, v.Ref, v.Key("name")} {
		if got := fmt.Sprint(x); got != "[sensitive]" || fmt.Sprintf("%#v", x) != got {
			t.Fatal("sensitive display exposed the value")
		}
	}
	if !v.IsSensitive() || !v.Key("name").IsSensitive() || v.Key("missing").IsSensitive() {
		t.Fatal("sensitivity is not tied to the node's buffers")
	}
	reveals(t, v.Key("name"), "private")
	reveals(t, v.Key("count"), "1.10")
	reveals(t, v.Key("raw"), "\x00\xff")
	reveals(t, v.Key("empty"), "")
	if err := v.Reveal(func(*guatiao.RevealedBytes) { t.Fatal("revealed a map") }); !errors.Is(err, guatiao.ErrWrongKind) {
		t.Fatal(err)
	}
	plain, err := guatiao.NewValue(map[string]any{"nested": v.Key("name"), "label": "public"})
	if err != nil {
		t.Fatal(err)
	}
	defer plain.Close()
	if !plain.IsSensitive() || plain.String() != "[sensitive]" || plain.Key("label").String() != `"public"` {
		t.Fatal("a copied secret lost its sensitivity")
	}
}

func TestRevealGuardsTheOwner(t *testing.T) {
	v := newSecret(t, map[string]string{"name": "private"})
	m, err := v.Map()
	if err != nil {
		t.Fatal(err)
	}
	view, err := guatiao.Borrow(func() unsafe.Pointer {
		p, _ := v.Key("name").Raw()
		return p
	}, v)
	if err != nil {
		t.Fatal(err)
	}
	if err := view.Reveal(func(b *guatiao.RevealedBytes) {
		for _, err := range []error{v.Close(), v.Wipe(), m.Clear(), m.Set("name", "different")} {
			if !errors.Is(err, guatiao.ErrBusy) {
				t.Fatalf("a reveal allowed a write: %v", err)
			}
		}
		if !b.Equal([]byte("private")) {
			t.Fatal("the revealed bytes changed")
		}
	}); err != nil {
		t.Fatal(err)
	}
	var readers sync.WaitGroup
	for range 2 {
		readers.Go(func() {
			if err := view.Reveal(func(b *guatiao.RevealedBytes) {
				if !b.Equal([]byte("private")) {
					t.Error("concurrent reveal returned different bytes")
				}
			}); err != nil {
				t.Error(err)
			}
		})
	}
	readers.Wait()
	func() {
		defer func() {
			if recover() == nil {
				t.Error("the callback did not panic")
			}
		}()
		v.Key("name").Reveal(func(*guatiao.RevealedBytes) { panic("reader") })
	}()
	if err := v.Wipe(); err != nil || !v.Closed() {
		t.Fatalf("wipe left the value open: %v", err)
	}
	if err := v.Wipe(); err != nil || v.IsSensitive() {
		t.Fatalf("second wipe: %v", err)
	}
	if err := view.Reveal(func(*guatiao.RevealedBytes) { t.Fatal("revealed a closed value") }); !errors.Is(err, guatiao.ErrClosed) {
		t.Fatal(err)
	}
}

func TestWipeFreesAnOrdinaryTree(t *testing.T) {
	c, in := counting(t)
	v, err := guatiao.NewValue(map[string]any{"key": []any{"value", []byte{1}}}, in)
	if err != nil {
		t.Fatal(err)
	}
	defer v.Close()
	if c.Live() == 0 || v.IsSensitive() {
		t.Fatal("tree did not use the counting allocator")
	}
	if err := v.Wipe(); err != nil || c.Live() != 0 {
		t.Fatalf("wipe left allocations: %v", err)
	}
	if c.Unwiped() != 0 {
		t.Fatal("wipe released plaintext")
	}
	control, err := guatiao.NewValue("control", in)
	if err != nil {
		t.Fatal(err)
	}
	control.Close()
	if c.Unwiped() == 0 {
		t.Fatal("the allocator missed a buffer freed without wiping")
	}
}

type vault struct{ in guatiao.Option }

func (v vault) Read(key string) (*guatiao.Value, error) {
	if key != "good" {
		return nil, guatiao.Errorf(guatiao.NotFound, "private message")
	}
	return guatiao.NewValue([]byte("private"), v.in)
}

func (v vault) Every() (*guatiao.Value, error) {
	return guatiao.NewValue(map[string]string{"pin": "9911"}, v.in)
}

func (v vault) History() (*guatiao.Value, error) {
	return guatiao.NewValue([]string{"8866"}, v.in)
}

func (v vault) Pin() (*guatiao.Value, error) { return guatiao.NewValue("9911", v.in) }
func (vault) Count() (uint32, error)         { return 1, nil }
func (vault) Label() (string, error)         { return "public", nil }

func TestGeneratedSensitiveSlots(t *testing.T) {
	c, in := counting(t)
	r, err := guatiao.NewRegistry("test-host", "1.0")
	if err != nil {
		t.Fatal(err)
	}
	defer r.Close()
	lib, err := guatiao.NewLibrary("test.vault", "1.0", guatiao.Single("keys", vault{in}, guatiao.ID("vault_keys"), testvault.VaultKind))
	if err != nil {
		t.Fatal(err)
	}
	defer lib.Close()
	if _, err := r.RegisterLibrary(lib); err != nil {
		t.Fatal(err)
	}
	remote, err := testvault.VaultKind.Bind(r, "vault_keys")
	if err != nil {
		t.Fatal(err)
	}
	for _, tc := range []struct {
		call func() (*guatiao.Value, error)
		leaf func(*guatiao.Value) guatiao.Ref
		want string
	}{
		{func() (*guatiao.Value, error) { return remote.Read("good") }, func(v *guatiao.Value) guatiao.Ref { return v.Ref }, "private"},
		{remote.Every, func(v *guatiao.Value) guatiao.Ref { return v.Key("pin") }, "9911"},
		{remote.History, func(v *guatiao.Value) guatiao.Ref { return v.Index(0) }, "8866"},
		{remote.Pin, func(v *guatiao.Value) guatiao.Ref { return v.Ref }, "9911"},
	} {
		v, err := tc.call()
		if err != nil {
			t.Fatal(err)
		}
		defer v.Close()
		if !v.IsSensitive() || !tc.leaf(v).IsSensitive() || c.Live() != 0 {
			t.Fatal("a sensitive answer kept the provider's allocator")
		}
		reveals(t, tc.leaf(v), tc.want)
	}
	if n, err := remote.Count(); n != 1 || err != nil {
		t.Fatalf("scalar: %d, %v", n, err)
	}
	if text, err := remote.Label(); text != "public" || err != nil {
		t.Fatalf("unmarked text: %q, %v", text, err)
	}
	if _, err := remote.Read("missing"); !errors.Is(err, guatiao.ErrNotFound) || !bytes.Contains([]byte(err.Error()), []byte("[sensitive]")) || bytes.Contains([]byte(err.Error()), []byte("private message")) {
		t.Fatalf("sensitive refusal: %v", err)
	}
	if c.Unwiped() != 0 {
		t.Fatal("a sensitive answer released the provider's plaintext unwiped")
	}
}

func TestRevealedBytesIsReadOnlyAndExpires(t *testing.T) {
	v := newSecret(t, "private")
	typ := reflect.TypeFor[*guatiao.RevealedBytes]()
	for i := range typ.NumMethod() {
		m := typ.Method(i)
		for j := range m.Type.NumOut() {
			switch m.Type.Out(j).Kind() {
			case reflect.Slice, reflect.Pointer, reflect.UnsafePointer, reflect.String:
				t.Fatalf("%s returns %s, which could carry the memory out", m.Name, m.Type.Out(j))
			}
		}
	}
	var kept *guatiao.RevealedBytes
	if err := v.Reveal(func(b *guatiao.RevealedBytes) {
		kept = b
		buf := make([]byte, 3)
		if b.Len() != 7 || b.At(0) != 'p' || b.CopyTo(buf) != 3 || string(buf) != "pri" {
			t.Fatal("the view reads the wrong bytes")
		}
	}); err != nil {
		t.Fatal(err)
	}
	if err := v.Close(); err != nil {
		t.Fatal(err)
	}
	for name, use := range map[string]func(){
		"Len":    func() { kept.Len() },
		"At":     func() { kept.At(0) },
		"CopyTo": func() { kept.CopyTo(make([]byte, 1)) },
		"Equal":  func() { kept.Equal(nil) },
	} {
		func() {
			defer func() {
				if r := recover(); r == nil || !strings.Contains(fmt.Sprint(r), "after its Reveal callback") {
					t.Errorf("%s on a kept view: %v", name, r)
				}
			}()
			use()
		}()
	}
}

func TestRevealDoesNotCopyTheBytes(t *testing.T) {
	v := newSecret(t, strings.Repeat("x", 1<<20))
	want := []byte(strings.Repeat("x", 1<<20))
	var before, after runtime.MemStats
	runtime.ReadMemStats(&before)
	for range 20 {
		if err := v.Reveal(func(b *guatiao.RevealedBytes) {
			if !b.Equal(want) {
				t.Fatal("the bytes differ")
			}
		}); err != nil {
			t.Fatal(err)
		}
	}
	runtime.ReadMemStats(&after)
	if grew := after.TotalAlloc - before.TotalAlloc; grew > 1<<16 {
		t.Fatalf("20 reveals of 1 MiB allocated %d bytes in Go", grew)
	}
}

func TestDecodeErrorsOfASensitiveValueNameNoText(t *testing.T) {
	huge := newSecret(t, guatiao.Number("123456789012345678901234567890"))
	frac := newSecret(t, guatiao.Number("5551234.567"))
	keyed := newSecret(t, map[string]any{"hunter2": guatiao.Number("77777777777777777777777")})
	for name, decode := range map[string]func() error{
		"int":    func() error { var x int; return huge.Decode(&x) },
		"uint":   func() error { var x uint8; return huge.Decode(&x) },
		"big":    func() error { var x big.Int; return frac.Decode(&x) },
		"key":    func() error { var x map[int]int; return keyed.Decode(&x) },
		"nested": func() error { var x map[string]int; return keyed.Decode(&x) },
	} {
		err := decode()
		if err == nil {
			t.Errorf("%s decoded", name)
			continue
		}
		for _, secret := range []string{"1234567890", "5551234", "hunter2", "7777777"} {
			if strings.Contains(err.Error(), secret) {
				t.Errorf("%s: the error quotes the value: %v", name, err)
			}
		}
	}
	plain, err := guatiao.NewValue(guatiao.Number("123456789012345678901234567890"))
	if err != nil {
		t.Fatal(err)
	}
	defer plain.Close()
	var x int
	if err := plain.Decode(&x); err == nil || !strings.Contains(err.Error(), "1234567890") {
		t.Fatalf("an ordinary value lost its diagnostic: %v", err)
	}
}
