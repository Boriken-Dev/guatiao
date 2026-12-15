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
	if err := v.Reveal(func([]byte) {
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
	if err := v.Reveal(func([]byte) { t.Fatal("revealed a lent value") }); !errors.Is(err, ErrBusy) {
		t.Fatal(err)
	}
}
