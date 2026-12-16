// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package guatiao

import (
	"errors"
	"testing"

	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao/internal/native"
)

func TestSensitiveCallerLocalizesAnAnswerThatIgnoredTheCarrier(t *testing.T) {
	alloc, err := WipingAlloc()
	if err != nil {
		t.Fatal(err)
	}
	for _, text := range []bool{false, true} {
		c := &Call{slot: &SlotSpec{Sensitive: true}, home: alloc}
		defer c.End()
		out := c.Out(ValueClass)
		if !native.AllocIsWiping(native.OwnedAlloc(native.Payload(out))) {
			t.Fatal("sensitive carrier did not name the wiping allocator")
		}
		foreign := native.NewCounting()
		defer foreign.Close()
		plain, err := NewValue("foreign", InAllocator(foreign.Alloc()))
		if err != nil {
			t.Fatal(err)
		}
		node, err := plain.takeRoot()
		if err != nil {
			t.Fatal(err)
		}
		plain.Close()
		if text {
			out = c.OutText()
			native.Copy(out, native.Payload(node), native.SizeString)
		} else {
			native.Copy(out, node, native.SizeValue)
		}
		native.Free(node)
		var answer *Value
		if text {
			answer, err = c.AnswerSensitiveText(out)
		} else {
			err = c.Answer(out, ValueClass, &answer)
		}
		if err != nil {
			t.Fatal(err)
		}
		defer answer.Close()
		if foreign.Live() != 0 || foreign.Unwiped() != 0 || !answer.IsSensitive() {
			t.Fatal("the answer kept the foreign allocation")
		}
	}
}

func TestRevealPreventsMovingOrLendingATree(t *testing.T) {
	alloc, err := WipingAlloc()
	if err != nil {
		t.Fatal(err)
	}
	v, err := NewValue("secret", InAllocator(alloc))
	if err != nil {
		t.Fatal(err)
	}
	defer v.Close()
	c := &Call{slot: &SlotSpec{}}
	defer c.End()
	if err := v.Reveal(func(*RevealedBytes) {
		if _, err := c.Take(v, ValueClass); !errors.Is(err, ErrBusy) {
			t.Fatalf("taking a revealed value: %v", err)
		}
		if _, err := c.Lend(v, ValueClass); !errors.Is(err, ErrBusy) {
			t.Fatalf("lending a revealed value: %v", err)
		}
	}); err != nil {
		t.Fatal(err)
	}
	if _, err := c.Lend(v, ValueClass); err != nil {
		t.Fatal(err)
	}
	if err := v.Reveal(func(*RevealedBytes) { t.Fatal("revealed a lent value") }); !errors.Is(err, ErrBusy) {
		t.Fatal(err)
	}
}

func TestOneValueIsNotLentTwiceOrLentAndBorrowed(t *testing.T) {
	v, err := NewValue(map[string]any{"a": 1})
	if err != nil {
		t.Fatal(err)
	}
	defer v.Close()
	c := &Call{slot: &SlotSpec{}}
	defer c.End()
	if _, err := c.Lend(v, MapClass); err != nil {
		t.Fatal(err)
	}
	if _, err := c.Lend(v, MapClass); !errors.Is(err, ErrBusy) {
		t.Fatalf("a second lend of one value: %v", err)
	}
	if _, err := c.Borrow(v, MapClass); !errors.Is(err, ErrBusy) {
		t.Fatalf("borrowing a lent value: %v", err)
	}
	if _, err := c.Borrow(v.Ref, ValueClass); !errors.Is(err, ErrBusy) {
		t.Fatalf("borrowing a lent value through its view: %v", err)
	}
	other := &Call{slot: &SlotSpec{}}
	defer other.End()
	if _, err := other.Lend(v, MapClass); !errors.Is(err, ErrBusy) {
		t.Fatalf("lending a value another call has lent: %v", err)
	}
}

func TestBorrowedPlainDataOfASensitiveSlotLivesInTheWipingAllocator(t *testing.T) {
	home := native.NewCounting()
	defer home.Close()
	c := &Call{slot: &SlotSpec{Sensitive: true}, home: home.Alloc()}
	p, err := c.Borrow(map[string]any{"pin": "9911"}, MapClass)
	if err != nil || p == nil {
		t.Fatal(err)
	}
	if home.Live() == 0 {
		t.Fatal("the borrowed argument was built outside the slot's allocator")
	}
	c.End()
	if home.Live() != 0 || home.Unwiped() != 0 {
		t.Fatalf("the argument was released with %d blocks out and %d unwiped", home.Live(), home.Unwiped())
	}
}
