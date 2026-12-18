// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package guatiao

import (
	"errors"
	"strings"
	"testing"

	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao/internal/native"
)

func TestAnAllocatorClaimingTheWipesBitIsWipingAndItsTreesAreSensitive(t *testing.T) {
	if _, err := WipingAlloc(); err != nil {
		t.Fatal(err)
	}
	mine := native.NewCounting()
	defer mine.Close()
	if native.AllocIsWiping(mine.Alloc()) {
		t.Fatal("an allocator with no flags was taken for a wiping one")
	}
	plain, err := NewValue("x", InAllocator(mine.Alloc()))
	if err != nil {
		t.Fatal(err)
	}
	if plain.IsSensitive() {
		t.Fatal("a tree in an allocator that does not claim the bit is sensitive")
	}
	plain.Close()
	mine.SetFlags(AllocWipes)
	if !native.AllocIsWiping(mine.Alloc()) {
		t.Fatal("an allocator claiming the bit was not recognised")
	}
	secret, err := NewValue("x", InAllocator(mine.Alloc()))
	if err != nil {
		t.Fatal(err)
	}
	if !secret.IsSensitive() {
		t.Fatal("a tree in an allocator claiming the bit is not sensitive")
	}
	secret.Close()
	mine.SetFlags(0x80000000)
	if native.AllocIsWiping(mine.Alloc()) {
		t.Fatal("an unknown bit was accepted")
	}
}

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

const refusedSecret = "hunter2-SECRET"

func TestSensitiveRefusalCarriesOnlyThePlaceholder(t *testing.T) {
	home, err := WipingAlloc()
	if err != nil {
		t.Fatal(err)
	}
	for _, fallible := range []bool{true, false} {
		for _, message := range []string{refusedSecret, ""} {
			foreign := native.NewCounting()
			c := &Call{slot: &SlotSpec{Name: "read", Fallible: fallible, Sensitive: true}, home: home}
			if fallible {
				native.WriteProviderErrorIn(c.Err(), uint32(NotFound), message, foreign.Alloc())
			}
			err := c.Status(uint32(NotFound))
			var e *Error
			if !errors.As(err, &e) || e.Status != NotFound || e.Message != sensitiveDisplay || strings.Contains(err.Error(), refusedSecret) {
				t.Fatalf("fallible %v, message %q: %v", fallible, message, err)
			}
			c.End()
			if foreign.Live() != 0 || foreign.Unwiped() != 0 {
				t.Fatalf("the refusal's words stayed in their allocator: %d blocks, %d unwiped", foreign.Live(), foreign.Unwiped())
			}
			foreign.Close()
		}
	}
}

func TestPlainRefusalKeepsItsWords(t *testing.T) {
	c := &Call{slot: &SlotSpec{Name: "label", Fallible: true}}
	native.WriteProviderError(c.Err(), uint32(NotFound), "plain words")
	defer c.End()
	var e *Error
	if err := c.Status(uint32(NotFound)); !errors.As(err, &e) || e.Message != "plain words" {
		t.Fatalf("a plain refusal lost its words: %v", err)
	}
}

func TestSensitiveRefusalFreesEveryShapeOfAnswerUnread(t *testing.T) {
	home, err := WipingAlloc()
	if err != nil {
		t.Fatal(err)
	}
	for _, shape := range []struct {
		name  string
		plain any
		class TreeClass
		text  bool
	}{
		{"value", refusedSecret, ValueClass, false},
		{"map", map[string]any{"key": refusedSecret}, MapClass, false},
		{"list", []any{refusedSecret}, ListClass, false},
		{"text", refusedSecret, ValueClass, true},
	} {
		foreign := native.NewCounting()
		answered, err := NewValue(shape.plain, InAllocator(foreign.Alloc()))
		if err != nil {
			t.Fatal(err)
		}
		node, err := answered.takeRoot()
		if err != nil {
			t.Fatal(err)
		}
		answered.Close()
		c := &Call{slot: &SlotSpec{Name: "read", Fallible: true, Sensitive: true}, home: home}
		switch {
		case shape.text:
			native.Copy(c.OutText(), native.Payload(node), native.SizeString)
		case shape.class == ValueClass:
			native.Copy(c.Out(shape.class), node, native.SizeValue)
		default:
			native.Copy(c.Out(shape.class), native.Payload(node), native.SizeMap)
		}
		native.Free(node)
		native.WriteProviderErrorIn(c.Err(), uint32(NotFound), refusedSecret, foreign.Alloc())
		if err := c.Status(uint32(NotFound)); !errors.Is(err, ErrNotFound) {
			t.Fatalf("%s: %v", shape.name, err)
		}
		c.End()
		if foreign.Live() != 0 || foreign.Unwiped() != 0 {
			t.Fatalf("%s: the refused answer stayed in its allocator: %d blocks, %d unwiped", shape.name, foreign.Live(), foreign.Unwiped())
		}
		foreign.Close()
	}
}

func TestSensitiveProviderBuildsItsRefusalInTheWipingAllocator(t *testing.T) {
	d := newKindDesc(KindSpec{Name: "vault", Slots: []SlotSpec{
		{Name: "read", Fallible: true, Sensitive: true},
		{Name: "pin", Sensitive: true},
		{Name: "label", Fallible: true},
	}})
	refuse := func(*Served) error { return &Error{Status: NotFound, Message: refusedSecret} }
	var warned []string
	was := Warn
	Warn = func(err error) { warned = append(warned, err.Error()) }
	defer func() { Warn = was }()
	for i, wiping := range []bool{true, false} {
		errp := native.Calloc(native.SizeProviderErr)
		if st := serve(d, 0, errp, i*2, refuse); st != uint32(NotFound) {
			t.Fatalf("slot %d: status %d", i, st)
		}
		if got := native.AllocIsWiping(native.ProviderErrorAlloc(errp)); got != wiping {
			t.Fatalf("slot %d: the message is in the wiping allocator: %v", i, got)
		}
		native.WipeProviderError(errp)
		native.Free(errp)
	}
	if st := serve(d, 0, nil, 1, refuse); st != uint32(NotFound) {
		t.Fatalf("pin: status %d", st)
	}
	if len(warned) != 1 || !strings.Contains(warned[0], sensitiveDisplay) || strings.Contains(warned[0], refusedSecret) {
		t.Fatalf("a sensitive slot that cannot fail logged %q", warned)
	}
}

func TestSensitiveSlotBuildsItsArgumentsInTheWipingAllocator(t *testing.T) {
	home := native.NewCounting()
	defer home.Close()
	c := &Call{slot: &SlotSpec{Sensitive: true}, home: home.Alloc()}
	held, err := NewValue(map[string]any{"key": refusedSecret})
	if err != nil {
		t.Fatal(err)
	}
	defer held.Close()
	p, err := c.Borrow(held, MapClass)
	if err != nil || p != native.Payload(held.o.node) || home.Live() != 0 || held.IsSensitive() {
		t.Fatalf("a held Value was not passed as it is: %v", err)
	}
	for _, tc := range []struct {
		name  string
		take  any
		class TreeClass
	}{
		{"borrowed list", []any{refusedSecret}, ListClass},
		{"borrowed value", refusedSecret, ValueClass},
		{"handed over map", map[string]any{"key": refusedSecret}, MapClass},
		{"handed over view", held.Key("key"), ValueClass},
	} {
		before := home.Live()
		var err error
		if strings.HasPrefix(tc.name, "borrowed") {
			_, err = c.Borrow(tc.take, tc.class)
		} else {
			_, err = c.Take(tc.take, tc.class)
		}
		if err != nil {
			t.Fatalf("%s: %v", tc.name, err)
		}
		if home.Live() == before {
			t.Fatalf("%s was built outside the slot's allocator", tc.name)
		}
	}
	c.End()
	if home.Live() != 0 || home.Unwiped() != 0 {
		t.Fatalf("the arguments were released with %d blocks out and %d unwiped", home.Live(), home.Unwiped())
	}
}
