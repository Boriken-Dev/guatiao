// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package main

import (
	"bytes"
	"encoding/json"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao"
)

// A kind that grew: its description read and written, the shared vectors,
// the shelf kinds from their header, their document and Go interfaces.

type generationVector struct {
	Name        string            `json:"name"`
	Object      bool              `json:"object"`
	Slots       []json.RawMessage `json:"slots"`
	FloorHash   uint32            `json:"floor_hash"`
	Generations []uint32          `json:"generations"`
	Why         string            `json:"why"`
}

func generationVectors(t *testing.T) (grew, refused []generationVector) {
	t.Helper()
	var file struct {
		Generations []generationVector `json:"generations"`
		Refused     []generationVector `json:"generations_refused"`
	}
	if err := json.Unmarshal(repoFile(t, "crates", "guatiao-derive", "tests", "vectors", "floor_hash.json"), &file); err != nil {
		t.Fatal(err)
	}
	return file.Generations, file.Refused
}

// kindText is one kind of a vector as a document holds it, with
// generations when it has them.
func kindText(v generationVector, generations []uint32) []byte {
	kind := map[string]any{"name": v.Name, "floor_hash": v.FloorHash, "object": v.Object, "slots": v.Slots}
	if generations != nil {
		kind["generations"] = generations
	}
	text, _ := json.Marshal(kind)
	return text
}

func TestTheHashOfEachGenerationIsTheOneRustGivesTheSharedVectors(t *testing.T) {
	grew, _ := generationVectors(t)
	object := false
	for _, v := range grew {
		object = object || v.Object
		var slots []outSlot
		last := 0
		for _, raw := range v.Slots {
			var s outSlot
			if err := json.Unmarshal(raw, &s); err != nil {
				t.Fatal(err)
			}
			slots = append(slots, s)
			last = max(last, s.Since)
		}
		if got, err := floorHashOf(v.Object, slots); err != nil || got != v.FloorHash {
			t.Errorf("%s: floor hash %d (%v), Rust %d", v.Name, got, err, v.FloorHash)
		}
		if got, err := generationHashesOf(v.Object, slots, last); err != nil || !reflect.DeepEqual(got, v.Generations) {
			t.Errorf("%s: generations %v (%v), Rust %v", v.Name, got, err, v.Generations)
		}
		// One past the last generation is no generation.
		if _, err := guatiao.KindGenerationHash(kindText(v, nil), uint32(last+1)); !isStatus(err, guatiao.NotFound) {
			t.Errorf("%s: generation %d: %v", v.Name, last+1, err)
		}
		// Read from a document, each slot keeps its generation and the kind
		// its hashes, for the glue to lay the words out.
		doc, err := readDocument([]byte(`{"kinds": [` + string(kindText(v, v.Generations)) + `]}`))
		if err != nil {
			t.Fatalf("%s: %v", v.Name, err)
		}
		table, err := describedTable(doc, v.Name, v.Name+"_vtable")
		if err != nil {
			t.Fatal(err)
		}
		if !reflect.DeepEqual(table.generations, v.Generations) {
			t.Errorf("%s: %v", v.Name, table.generations)
		}
		for i, s := range table.slots {
			if s.since != slots[i].Since {
				t.Errorf("%s.%s: since %d", v.Name, s.name, s.since)
			}
		}
	}
	if len(grew) < 2 || !object {
		t.Fatalf("%d kinds that grew, an object kind among them: %t", len(grew), object)
	}
}

func isStatus(err error, status guatiao.Status) bool {
	e, ok := err.(*guatiao.Error)
	return ok && e.Status == status
}

func TestWhatTheSharedVectorsRefuseIsRefusedByTheReaderAndTheLibrary(t *testing.T) {
	_, refused := generationVectors(t)
	if len(refused) < 3 {
		t.Fatalf("%d refusals", len(refused))
	}
	for _, v := range refused {
		text := kindText(v, nil)
		if _, err := readDocument([]byte(`{"kinds": [` + string(text) + `]}`)); err == nil || !strings.Contains(err.Error(), v.Why) {
			t.Errorf("%s, the reader: %v", v.Name, err)
		}
		if _, err := guatiao.KindGenerationHash(text, 1); !isStatus(err, guatiao.BadValue) || !strings.Contains(err.Error(), v.Why) {
			t.Errorf("%s, the library: %v", v.Name, err)
		}
	}
}

// shelfDocument is the grown shelf document as data, to be changed.
func shelfDocument(t *testing.T) map[string]any {
	t.Helper()
	var doc map[string]any
	if err := json.Unmarshal(repoFile(t, "examples", "shelf_kind", "include", "shelf_kind.kinds.json"), &doc); err != nil {
		t.Fatal(err)
	}
	return doc
}

func shelfOf(doc map[string]any) map[string]any { return doc["kinds"].([]any)[0].(map[string]any) }

func slotOf(doc map[string]any, i int) map[string]any {
	return shelfOf(doc)["slots"].([]any)[i].(map[string]any)
}

func readsAs(t *testing.T, doc map[string]any) error {
	t.Helper()
	text, err := json.Marshal(doc)
	if err != nil {
		t.Fatal(err)
	}
	_, err = readDocument(text)
	return err
}

func TestGenerationsOfAnotherLengthThanTheSlotsReachAreRefused(t *testing.T) {
	doc := shelfDocument(t)
	if err := readsAs(t, doc); err != nil {
		t.Fatal(err)
	}
	shelfOf(doc)["generations"] = []any{}
	if err := readsAs(t, doc); err == nil || !strings.Contains(err.Error(), "the slots reach generation 1, and the kind holds 0 generation hashes") {
		t.Errorf("none: %v", err)
	}
	delete(shelfOf(doc), "generations")
	if err := readsAs(t, doc); err == nil || !strings.Contains(err.Error(), "the slots reach generation 1, and the kind holds 0 generation hashes") {
		t.Errorf("absent: %v", err)
	}
	shelfOf(doc)["generations"] = []any{1, 2}
	if err := readsAs(t, doc); err == nil || !strings.Contains(err.Error(), "the slots reach generation 1, and the kind holds 2 generation hashes") {
		t.Errorf("two: %v", err)
	}
	delete(slotOf(doc, 2), "since")
	shelfOf(doc)["generations"] = []any{1}
	if err := readsAs(t, doc); err == nil || !strings.Contains(err.Error(), "no slot says `since`: a kind that never grew has no `generations`") {
		t.Errorf("a kind that never grew: %v", err)
	}
}

func TestAFirstSlotWithASinceIsRefused(t *testing.T) {
	doc := shelfDocument(t)
	slotOf(doc, 0)["since"] = 1
	slotOf(doc, 0)["required"] = false
	delete(slotOf(doc, 2), "since")
	if err := readsAs(t, doc); err == nil ||
		!strings.Contains(err.Error(), "since is 1 on the first slot: a kind is born with at least one slot, of generation 0") {
		t.Errorf("%v", err)
	}
}

func TestASinceOf0IsRefusedInADocumentAndInADirective(t *testing.T) {
	doc := shelfDocument(t)
	slotOf(doc, 2)["since"] = 0
	if err := readsAs(t, doc); err == nil || !strings.Contains(err.Error(), "since is 0: a slot the kind was born with says no `since`") {
		t.Errorf("a document: %v", err)
	}
	src := strings.Replace(grownKinds, "//guatiao:since 1", "//guatiao:since 0", 1)
	if err := runBorn(pkg(t, src, ""), "k.kinds.json", "guatiao_kinds", false); err == nil ||
		!strings.Contains(err.Error(), "a generation is numbered from 1") {
		t.Errorf("a directive: %v", err)
	}
}

// The shelf kinds, born in Go, as a probe package writes them.
const grownKinds = `package probe

//guatiao:kind shelf
//guatiao:optional Capacitor
type Shelf interface {
	//guatiao:infallible
	Count() (uint64, error)
}

type Capacitor interface {
	//guatiao:since 1
	//guatiao:infallible
	Capacity() (uint64, error)
}
`

func TestDescribesTheShelfKindsAsTheirDocument(t *testing.T) {
	p, err := load(filepath.Join("testdata", "shelf"), "guatiao_kinds")
	if err != nil {
		t.Fatal(err)
	}
	got, err := p.describe()
	if err != nil {
		t.Fatal(err)
	}
	want := repoFile(t, "examples", "shelf_kind", "include", "shelf_kind.kinds.json")
	if !bytes.Equal(got, want) {
		t.Fatalf("the shelf kinds described from Go:\n%s", got)
	}
}

func TestWritesTheGlueOfAKindThatGrewAndOfOneThatNeverDid(t *testing.T) {
	dir := pkg(t, grownKinds, "")
	if err := runBorn(dir, "k.kinds.json", "guatiao_kinds", false); err != nil {
		t.Fatal(err)
	}
	text, _ := os.ReadFile(filepath.Join(dir, "k.kinds.json"))
	goSrc, _ := os.ReadFile(filepath.Join(dir, "guatiao_kinds.go"))
	for _, want := range []string{`"generations": [`, `"since": 1,`} {
		if !strings.Contains(string(text), want) {
			t.Errorf("no %q in\n%s", want, text)
		}
	}
	for _, want := range []string{"Generations: []uint32{", `{Name: "capacity", Since: 1, Required: false`} {
		if !strings.Contains(string(goSrc), want) {
			t.Errorf("no %q in\n%s", want, goSrc)
		}
	}
	never := strings.Replace(grownKinds, "\t//guatiao:since 1\n", "", 1)
	dir = pkg(t, never, "")
	if err := runBorn(dir, "k.kinds.json", "guatiao_kinds", false); err != nil {
		t.Fatal(err)
	}
	text, _ = os.ReadFile(filepath.Join(dir, "k.kinds.json"))
	goSrc, _ = os.ReadFile(filepath.Join(dir, "guatiao_kinds.go"))
	if strings.Contains(string(text), "since") || strings.Contains(string(text), "generations") ||
		strings.Contains(string(goSrc), "Since") || strings.Contains(string(goSrc), "Generations") {
		t.Fatalf("a kind that never grew is written as it was:\n%s\n%s", text, goSrc)
	}
}

func TestALaterSlotMarkedRequiredIsRefusedWithWords(t *testing.T) {
	const says = "a slot added after a kind was born may be absent, so it is optional"
	// Born in Go: the later slot's method is one of the kind's interface.
	src := `package probe

//guatiao:kind late
type Late interface {
	//guatiao:infallible
	A() (uint64, error)
	//guatiao:since 1
	//guatiao:infallible
	B() (uint64, error)
}
`
	if err := runBorn(pkg(t, src, ""), "k.kinds.json", "guatiao_kinds", false); err == nil || !strings.Contains(err.Error(), says) ||
		!strings.Contains(err.Error(), "declare it in an interface of its own that //guatiao:optional names") {
		t.Errorf("born in Go: %v", err)
	}
	// From a document: the slot of generation 1 is a method of the kind's
	// interface, which a table built before the kind grew cannot serve.
	src = `package probe

//guatiao:kind shelf
type Shelf interface {
	Count() (uint64, error)
	Pack(basket Basket) (uint64, error)
	Capacity() (uint64, error)
}

//guatiao:kind basket
type Basket interface {
	Put(item string) error
	Destroy() error
}

type ManyPutter interface {
	PutMany(item string, times uint64) error
}
`
	dir := pkg(t, src, "")
	if err := os.WriteFile(filepath.Join(dir, "k.kinds.json"), repoFile(t, "examples", "shelf_kind", "include", "shelf_kind.kinds.json"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := run(dir, "k.kinds.json", "guatiao_kinds", false); err == nil || !strings.Contains(err.Error(), says) ||
		!strings.Contains(err.Error(), "declare Capacity in an interface of its own, not in Shelf") {
		t.Errorf("from a document: %v", err)
	}
	// A directive saying another generation than the document is refused.
	src = strings.Replace(src, "\tCapacity() (uint64, error)\n", "", 1) +
		"\ntype Capacitor interface {\n\t//guatiao:since 2\n\tCapacity() (uint64, error)\n}\n"
	if err := os.WriteFile(filepath.Join(dir, "kinds.go"), []byte(src), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := run(dir, "k.kinds.json", "guatiao_kinds", false); err == nil ||
		!strings.Contains(err.Error(), "marked //guatiao:since 2, and the kind says generation 1") {
		t.Errorf("another generation: %v", err)
	}
}

func TestASlotNamedAsAGenerationsWordIsRefused(t *testing.T) {
	doc := shelfDocument(t)
	slotOf(doc, 2)["name"] = "shelf_generation_1"
	text, _ := json.Marshal(doc)
	src := `package probe

//guatiao:kind shelf
type Shelf interface {
	Count() (uint64, error)
	Pack(basket Basket) (uint64, error)
}

type Worder interface {
	ShelfGeneration1() (uint64, error)
}

//guatiao:kind basket
type Basket interface {
	Put(item string) error
	Destroy() error
}

type ManyPutter interface {
	PutMany(item string, times uint64) error
}
`
	dir := pkg(t, src, "")
	if err := os.WriteFile(filepath.Join(dir, "k.kinds.json"), text, 0o644); err != nil {
		t.Fatal(err)
	}
	if err := run(dir, "k.kinds.json", "guatiao_kinds", false); err == nil ||
		!strings.Contains(err.Error(), "the table's field of that name holds a generation's hash") {
		t.Fatalf("%v", err)
	}
}

// A kind that grew read from its header is the table its description
// declares, at each generation.
func TestReadsTheShelfHeaderAsItsDescription(t *testing.T) {
	for _, dir := range [][]string{{"examples", "shelf_kind"}, {"examples", "shelf_kind", "born"}} {
		include := filepath.Join(append(append([]string{"..", "..", "..", "..", ".."}, dir...), "include")...)
		hdr, err := os.ReadFile(filepath.Join(include, "shelf_kind.h"))
		if err != nil {
			t.Fatal(err)
		}
		text, err := os.ReadFile(filepath.Join(include, "shelf_kind.kinds.json"))
		if err != nil {
			t.Fatal(err)
		}
		doc, err := readDocument(text)
		if err != nil {
			t.Fatal(err)
		}
		for _, k := range doc.Kinds {
			fromHeader, err := readTable(string(hdr), k.Name+"_vtable")
			if err != nil {
				t.Fatal(err)
			}
			described, err := describedTable(doc, k.Name, k.Name+"_vtable")
			if err != nil {
				t.Fatal(err)
			}
			if !reflect.DeepEqual(fromHeader, described) {
				t.Errorf("%s:\nheader      %+v\ndescription %+v", k.Name, fromHeader, described)
			}
		}
	}
}
