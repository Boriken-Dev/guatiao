// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package main

import (
	"encoding/json"
	"fmt"

	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao"
)

// The kinds document a kind crate commits beside its header
// (<crate>.kinds.json), or a provider carries: what a kind is, as data.
type kindsDocument struct {
	Kinds []kindDescription `json:"kinds"`
}

type kindDescription struct {
	Name      string `json:"name"`
	FloorHash uint32 `json:"floor_hash"`
	// The hash of each generation after the first, for a kind that grew.
	Generations []uint32          `json:"generations"`
	Object      bool              `json:"object"`
	Slots       []slotDescription `json:"slots"`
}

type slotDescription struct {
	Name     string `json:"name"`
	Required bool   `json:"required"`
	// The generation the slot came in; absent for one the kind was born with.
	Since     *int             `json:"since"`
	Fallible  bool             `json:"fallible"`
	Sensitive bool             `json:"sensitive"`
	Args      []argDescription `json:"args"`
	Answer    *argDescription  `json:"answer"`
}

type argDescription struct {
	Name string `json:"name"`
	Type string `json:"type"`
	Pass string `json:"pass"`
	Kind string `json:"kind"`
	// A borrowed value that may be no value at all.
	Nullable bool `json:"nullable"`
	// The record a records argument lends, Rust's and C's alone.
	Record string `json:"record"`
}

// cScalars are the C types a description's scalar types are, as a kind
// header spells them.
var cScalars = map[string]string{
	"bool": "bool", "i8": "int8_t", "i16": "int16_t", "i32": "int32_t", "i64": "int64_t",
	"u8": "uint8_t", "u16": "uint16_t", "u32": "uint32_t", "u64": "uint64_t",
	"isize": "intptr_t", "usize": "size_t", "f32": "float", "f64": "double",
}

var cTrees = map[string]string{"value": "guatiao_value", "map": "guatiao_map", "list": "guatiao_list"}

func readDocument(text []byte) (*kindsDocument, error) {
	var doc kindsDocument
	if err := json.Unmarshal(text, &doc); err != nil {
		return nil, fmt.Errorf("not a kinds document: %w", err)
	}
	if doc.Kinds == nil {
		return nil, fmt.Errorf(`a kinds document is {"kinds": [...]}`)
	}
	for _, k := range doc.Kinds {
		slots := make([]slotGeneration, len(k.Slots))
		for i, s := range k.Slots {
			if s.Since != nil && *s.Since < 1 {
				return nil, fmt.Errorf("`%s.%s`: since is %d: a slot the kind was born with says no `since`", k.Name, s.Name, *s.Since)
			}
			slots[i] = slotGeneration{name: s.Name, since: s.since(), required: s.Required}
		}
		if err := generationsInOrder(k.Name, slots, len(k.Generations)); err != nil {
			return nil, err
		}
	}
	return &doc, nil
}

func (s slotDescription) since() int {
	if s.Since == nil {
		return 0
	}
	return *s.Since
}

// slotGeneration is what generationsInOrder reads of a slot.
type slotGeneration struct {
	name     string
	since    int
	required bool
}

// generationsInOrder checks that the generations of a kind's slots follow
// one another, from 1 with none left out, that a later slot is optional,
// and that the kind holds one hash for each generation after the first,
// in the words the library's reader uses.
func generationsInOrder(kind string, slots []slotGeneration, hashes int) error {
	last := 0
	for i, s := range slots {
		where := "`" + kind + "." + s.name + "`"
		switch {
		case i == 0 && s.since > 0:
			return fmt.Errorf("%s: since is %d on the first slot: a kind is born with at least one slot, of generation 0", where, s.since)
		case s.since < last:
			return fmt.Errorf("%s is of generation %d, after a slot of generation %d: "+
				"a generation's slots come after every earlier generation's", where, s.since, last)
		case s.since > last+1:
			return fmt.Errorf("%s: since is %d, after generation %d: generations are numbered from 1 with none left out",
				where, s.since, last)
		case s.since > 0 && s.required:
			return fmt.Errorf("%s is required and of generation %d: "+
				"a slot added after a kind was born may be absent, so it is optional", where, s.since)
		}
		last = s.since
	}
	if hashes != last {
		if last == 0 {
			return fmt.Errorf("`%s`: no slot says `since`: a kind that never grew has no `generations`", kind)
		}
		return fmt.Errorf("`%s`: the slots reach generation %d, and the kind holds %d generation hashes: "+
			"one for each generation after the first", kind, last, hashes)
	}
	return nil
}

// checkDocument has the guatiao library read each kind of a document
// (guatiao.KindFloorHash reads one as the library's document reader does),
// so what no kind may declare is refused before any glue is written.
func checkDocument(text []byte) error {
	var doc struct {
		Kinds []json.RawMessage `json:"kinds"`
	}
	if err := json.Unmarshal(text, &doc); err != nil {
		return fmt.Errorf("not a kinds document: %w", err)
	}
	for i, kind := range doc.Kinds {
		if _, err := guatiao.KindFloorHash(kind); err != nil {
			return fmt.Errorf("kinds[%d]: %w", i, err)
		}
	}
	return nil
}

// describedTable is the table of the kind named kind, as a kind header
// would declare it under the name table: the same slots, arguments and
// lent marks readTable finds in a header, so the glue is the same
// whichever the kind was read from.
func describedTable(doc *kindsDocument, kind, table string) (*cTable, error) {
	var found *kindDescription
	for i := range doc.Kinds {
		if doc.Kinds[i].Name == kind {
			found = &doc.Kinds[i]
		}
	}
	if found == nil {
		return nil, fmt.Errorf("the document describes no kind %s", kind)
	}
	if why, ok := onlyRustAndC(doc)[kind]; ok {
		return nil, fmt.Errorf("the kind %s is not written for Go: %s", kind, why)
	}
	t := &cTable{name: table, floorHash: found.FloorHash, generations: found.Generations, object: found.Object}
	for _, s := range found.Slots {
		where := kind + "." + s.Name
		slot := cSlot{name: s.Name, since: s.since(), ret: "guatiao_status", lent: map[string]bool{}, nullable: map[string]bool{}, sensitive: s.Sensitive,
			params: []cParam{{typ: "void *", name: "ctx"}}}
		for _, a := range s.Args {
			typ, err := cArg(a, where)
			if err != nil {
				return nil, err
			}
			name := cName(a.Name, s.Args)
			if a.Pass == "lent" && cTrees[a.Type] != "" {
				slot.lent[name] = true
			}
			if a.Nullable {
				slot.nullable[name] = true
			}
			slot.params = append(slot.params, cParam{typ: typ, name: name})
		}
		if s.Answer != nil {
			typ, err := cAnswer(*s.Answer, where)
			if err != nil {
				return nil, err
			}
			slot.params = append(slot.params, cParam{typ: typ, name: "out"})
		}
		if s.Fallible {
			slot.params = append(slot.params, cParam{typ: "guatiao_provider_error *", name: "err"})
		}
		t.slots = append(t.slots, slot)
	}
	return t, nil
}

// onlyRustAndC says, by name, why only Rust and C carry each kind of doc
// that they alone do, in the core's words: a slot of it takes records,
// the caller's records written in place as a bytes_mut is ("slot `pull`
// takes records (`Unit`), which only Rust and C carry"), or a slot of it
// takes or answers an object of such a kind ("`converter` opens a `run`: "
// then the other's reason), whatever the path between the two. The
// library's reader has refused records where none crosses.
func onlyRustAndC(doc *kindsDocument) map[string]string {
	why := map[string]string{}
	for _, k := range doc.Kinds {
		for _, s := range k.Slots {
			for _, a := range s.Args {
				if _, done := why[k.Name]; a.Type == "records" && !done {
					why[k.Name] = fmt.Sprintf("slot `%s` takes records (`%s`), which only Rust and C carry", s.Name, a.Record)
				}
			}
		}
	}
	for changed := true; changed; {
		changed = false
		for _, k := range doc.Kinds {
			if _, done := why[k.Name]; done {
				continue
			}
		opens:
			for _, s := range k.Slots {
				named := append([]argDescription{}, s.Args...)
				if s.Answer != nil {
					named = append(named, *s.Answer)
				}
				for _, a := range named {
					if other, ok := why[a.Kind]; ok && a.Type == "object" && a.Kind != k.Name {
						why[k.Name] = fmt.Sprintf("`%s` opens a `%s`: %s", k.Name, a.Kind, other)
						changed = true
						break opens
					}
				}
			}
		}
	}
	return why
}

// cName is an argument's name in the slot's prototype, as a kind header
// renders it: one named ctx, out or err, the prototype's own parameters,
// gains _ until no argument of the slot has the name, so it neither meets
// them in the glue nor passes for the answer.
func cName(name string, args []argDescription) string {
	switch name {
	case "ctx", "out", "err":
	default:
		return name
	}
	taken := func(n string) bool {
		for _, a := range args {
			if a.Name == n {
				return true
			}
		}
		return false
	}
	for name += "_"; taken(name); name += "_" {
	}
	return name
}

func cArg(a argDescription, where string) (string, error) {
	if c, ok := cScalars[a.Type]; ok {
		return c, nil
	}
	switch a.Type {
	case "str":
		return "guatiao_str", nil
	case "bytes":
		return "guatiao_bytes", nil
	case "bytes_mut":
		return "guatiao_bytes_mut", nil
	case "records":
		// A bytes_mut of records: onlyRustAndC refuses its kind first.
		return "", fmt.Errorf("%s(%s): records cross from Rust and C only", where, a.Name)
	case "object":
		switch a.Pass {
		case "taken":
			return "guatiao_object", nil
		case "lent":
			return "const guatiao_object *", nil
		}
		return "", fmt.Errorf("%s(%s): an object is passed taken or lent, not %q", where, a.Name, a.Pass)
	}
	tree, ok := cTrees[a.Type]
	if !ok {
		return "", fmt.Errorf("%s(%s): %q is no argument type", where, a.Name, a.Type)
	}
	switch a.Pass {
	case "borrowed":
		return "const " + tree + " *", nil
	case "taken", "lent":
		return tree + " *", nil
	}
	return "", fmt.Errorf("%s(%s): a %s is passed borrowed, taken or lent, not %q", where, a.Name, a.Type, a.Pass)
}

func cAnswer(a argDescription, where string) (string, error) {
	if c, ok := cScalars[a.Type]; ok {
		return c + " *", nil
	}
	switch a.Type {
	case "text":
		return "guatiao_string *", nil
	case "object":
		return "guatiao_object *", nil
	}
	if tree, ok := cTrees[a.Type]; ok {
		return tree + " *", nil
	}
	return "", fmt.Errorf("%s: an answer cannot be %q", where, a.Type)
}
