// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package main

import (
	"fmt"
	"regexp"
	"strconv"
	"strings"
)

// cTable is one kind table as a C header declares it.
type cTable struct {
	name      string
	floorHash uint32
	// The hash of each generation after the first, for a kind that grew.
	generations []uint32
	object      bool
	slots       []cSlot
}

// cSlot is one function pointer field of a table.
type cSlot struct {
	name string
	// The generation the slot came in: 0 for one the kind was born with.
	since  int
	ret    string
	params []cParam
	// lent are the arguments the field's comment calls lent.
	lent map[string]bool
	// nullable are the borrowed values a description says may be none.
	nullable  map[string]bool
	sensitive bool
}

type cParam struct {
	typ, name string
}

var lentRe = regexp.MustCompile("Lent for the call, not handed over: ([^.]*)\\.")
var tickRe = regexp.MustCompile("`([A-Za-z_][A-Za-z0-9_]*)`")
var wordRe = regexp.MustCompile(`^uintptr_t ([a-z][a-z0-9_]*)_generation_([1-9][0-9]*)$`)

// readTable reads the table named name, and its floor hash, from a header
// rendered the way the guatiao kinds' headers are: a typedef'd struct of a
// guatiao_kind_header and function pointer fields, each optionally after a
// comment, then `#define <name>_FLOOR_HASH <n>`. A kind that grew starts
// each later generation with a field `uintptr_t <kind>_generation_<n>`,
// whose hash the header defines as <KIND>_GENERATION_<n>.
func readTable(header, name string) (*cTable, error) {
	start := strings.Index(header, "typedef struct "+name+" {")
	if start < 0 {
		return nil, fmt.Errorf("the header declares no table %s", name)
	}
	body := header[start+len("typedef struct "+name+" {"):]
	end := strings.Index(body, "} "+name+";")
	if end < 0 {
		return nil, fmt.Errorf("the table %s does not end as the header generator ends one", name)
	}
	body = body[:end]
	hash := regexp.MustCompile(`#define ` + regexp.QuoteMeta(name) + `_FLOOR_HASH (\d+)`).FindStringSubmatch(header)
	if hash == nil {
		return nil, fmt.Errorf("the header defines no %s_FLOOR_HASH", name)
	}
	h, err := strconv.ParseUint(hash[1], 10, 32)
	if err != nil {
		return nil, fmt.Errorf("%s_FLOOR_HASH: %w", name, err)
	}
	t := &cTable{name: name, floorHash: uint32(h)}
	fields, err := splitFields(body)
	if err != nil {
		return nil, fmt.Errorf("%s: %w", name, err)
	}
	if len(fields) == 0 || squash(fields[0].text) != "guatiao_kind_header header" {
		return nil, fmt.Errorf("%s does not start with a guatiao_kind_header", name)
	}
	since := 0
	for _, f := range fields[1:] {
		if w := wordRe.FindStringSubmatch(squash(f.text)); w != nil {
			n, _ := strconv.Atoi(w[2])
			if n != since+1 {
				return nil, fmt.Errorf("%s: %s_generation_%d after generation %d: generations are numbered from 1 with none left out",
					name, w[1], n, since)
			}
			define := fmt.Sprintf("%s_GENERATION_%d", strings.ToUpper(w[1]), n)
			hash := regexp.MustCompile(`#define ` + define + ` (\d+)`).FindStringSubmatch(header)
			if hash == nil {
				return nil, fmt.Errorf("the header defines no %s", define)
			}
			h, err := strconv.ParseUint(hash[1], 10, 32)
			if err != nil {
				return nil, fmt.Errorf("%s: %w", define, err)
			}
			since = n
			t.generations = append(t.generations, uint32(h))
			continue
		}
		slot, err := readSlot(f.text)
		if err != nil {
			return nil, fmt.Errorf("%s: %w", name, err)
		}
		slot.since = since
		slot.lent = map[string]bool{}
		// A header does not say a value may be none: //guatiao:nullable does.
		slot.nullable = map[string]bool{}
		if m := lentRe.FindStringSubmatch(f.comment); m != nil {
			for _, arg := range tickRe.FindAllStringSubmatch(m[1], -1) {
				slot.lent[arg[1]] = true
			}
		}
		t.slots = append(t.slots, slot)
	}
	if len(t.slots) > 0 && t.slots[0].name == "destroy" {
		d := t.slots[0]
		if d.ret != "void" || len(d.params) != 1 {
			return nil, fmt.Errorf("%s.destroy is not void (*destroy)(void *ctx)", name)
		}
		t.object = true
		t.slots = t.slots[1:]
	}
	// A header is no description the library could read: this is checked
	// here, as #[guatiao::kind] and the library's reader check it.
	if len(t.slots) == 0 {
		return nil, fmt.Errorf("%s: a kind needs at least one slot; an empty table serves nothing", name)
	}
	for _, s := range t.slots {
		if s.name == "header" {
			return nil, fmt.Errorf("%s.header: the table's first field is its header", name)
		}
		for i, prm := range s.params {
			for _, before := range s.params[:i] {
				if prm.name != "" && prm.name == before.name {
					return nil, fmt.Errorf("%s.%s: a parameter names %s a second time", name, s.name, prm.name)
				}
			}
		}
		fallible := len(s.params) > 1 && s.params[len(s.params)-1].typ == "guatiao_provider_error *"
		for _, prm := range s.params {
			switch {
			case prm.typ == "guatiao_bytes_mut" && !t.object:
				return nil, fmt.Errorf("%s.%s(%s): bytes written in place cross on an object kind only", name, s.name, prm.name)
			case strings.HasPrefix(prm.typ, "guatiao_records_"):
				// A bytes_mut of records. A header does not say which kind an
				// object is, so a kind opening this one is not seen here.
				return nil, fmt.Errorf("the kind %s is not written for Go: slot `%s` takes records (`%s`), which only Rust and C carry",
					name, s.name, strings.TrimPrefix(prm.typ, "guatiao_records_"))
			case !fallible && strings.HasPrefix(strings.TrimPrefix(prm.typ, "const "), "guatiao_object"):
				// Its table is checked where it arrives, which only a fallible slot can refuse.
				return nil, fmt.Errorf("%s.%s(%s): an object crosses on a fallible slot only", name, s.name, prm.name)
			}
		}
	}
	return t, nil
}

type field struct {
	text, comment string
}

// splitFields splits a struct body into its fields, each with the comment
// before it.
func splitFields(body string) ([]field, error) {
	var out []field
	var comment strings.Builder
	var text strings.Builder
	for i := 0; i < len(body); i++ {
		switch {
		case strings.HasPrefix(body[i:], "/*"):
			end := strings.Index(body[i+2:], "*/")
			if end < 0 {
				return nil, fmt.Errorf("an unterminated comment")
			}
			comment.WriteString(body[i+2 : i+2+end])
			i += end + 3
		case strings.HasPrefix(body[i:], "//"):
			end := strings.IndexByte(body[i:], '\n')
			if end < 0 {
				end = len(body) - i
			}
			comment.WriteString(body[i+2 : i+end])
			i += end
		case body[i] == ';':
			out = append(out, field{text: text.String(), comment: comment.String()})
			text.Reset()
			comment.Reset()
		default:
			text.WriteByte(body[i])
		}
	}
	if strings.TrimSpace(text.String()) != "" {
		return nil, fmt.Errorf("a field with no semicolon: %q", strings.TrimSpace(text.String()))
	}
	return out, nil
}

func squash(s string) string { return strings.Join(strings.Fields(s), " ") }

var slotRe = regexp.MustCompile(`^(.*?)\(\s*\*\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)\s*\((.*)\)$`)

func readSlot(text string) (cSlot, error) {
	m := slotRe.FindStringSubmatch(squash(text))
	if m == nil {
		return cSlot{}, fmt.Errorf("%q is not a function pointer field", squash(text))
	}
	s := cSlot{name: m[2], ret: strings.TrimSpace(m[1])}
	for _, p := range strings.Split(m[3], ",") {
		p = strings.TrimSpace(p)
		cut := strings.LastIndexFunc(p, func(r rune) bool { return r == ' ' || r == '*' })
		if cut < 0 {
			return cSlot{}, fmt.Errorf("%s: the argument %q has no name", s.name, p)
		}
		s.params = append(s.params, cParam{typ: squash(strings.ReplaceAll(p[:cut+1], "*", " * ")), name: p[cut+1:]})
	}
	if len(s.params) == 0 || s.params[0].typ != "void *" {
		return cSlot{}, fmt.Errorf("%s does not take void *ctx first", s.name)
	}
	return s, nil
}
