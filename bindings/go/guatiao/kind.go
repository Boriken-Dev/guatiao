// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package guatiao

import (
	"fmt"
	"reflect"
	"runtime"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"unsafe"

	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao/internal/native"
)

// TreeClass is how a tree crosses a slot: as a value, a map or a list.
// Code guatiao-kind generates names it; nothing else needs to.
type TreeClass uint8

// The classes.
const (
	ValueClass TreeClass = iota
	MapClass
	ListClass
)

func (c TreeClass) tag() uint32 {
	switch c {
	case MapClass:
		return native.TagMap
	case ListClass:
		return native.TagList
	}
	return native.TagAbsent
}

func (c TreeClass) String() string {
	return [...]string{"value", "map", "list"}[c]
}

// KindSpec is a kind's table as guatiao-kind reads it from the C header:
// its name, its floor hash, whether it is an object kind (destroy first),
// and its slots in the header's order. A kind that grew has Generations,
// the hash of each generation after the first (<KIND>_GENERATION_<n> in
// its header), and slots with a Since; each such generation starts with a
// pointer-sized word holding its hash, then its slots. Generated code
// writes one; nothing else needs to.
type KindSpec struct {
	Name        string
	FloorHash   uint32
	Generations []uint32
	Object      bool
	Slots       []SlotSpec
}

// SlotSpec is one slot of a KindSpec: its name as the header spells it,
// the generation it came in (0 for one the kind was born with), whether
// it is required, fallible or sensitive, the C function serving it, and
// the interface whose method it is.
type SlotSpec struct {
	Name      string
	Since     int
	Required  bool
	Fallible  bool
	Sensitive bool
	Serve     unsafe.Pointer
	Iface     reflect.Type
}

type kindDesc struct {
	spec   KindSpec
	at     []uintptr        // each slot's offset in the table
	words  []generationWord // each later generation's word, in order
	floor  uintptr          // where generation 0 ends: the smallest table a remote accepts
	size   uintptr          // the whole table this side knows
	tables sync.Map
}

type generationWord struct {
	at   uintptr
	hash uint32
}

// newKindDesc lays spec's table out, and panics on a spec whose
// generations do not follow one another from 1, whose later slot is
// required, or whose hashes are not one per later generation: guatiao-kind
// refuses such a kind before it writes any glue.
func newKindDesc(spec KindSpec) *kindDesc {
	d := &kindDesc{spec: spec}
	at := native.SizeKindHeader
	if spec.Object {
		at += native.Word
	}
	reached := 0
	for _, s := range spec.Slots {
		if s.Since != reached {
			if s.Since != reached+1 || len(d.at) == 0 || s.Since > len(spec.Generations) || s.Required {
				panic(fmt.Sprintf("guatiao: %s.%s: since %d after generation %d, required %t, %d generation hashes",
					spec.Name, s.Name, s.Since, reached, s.Required, len(spec.Generations)))
			}
			reached = s.Since
			d.words = append(d.words, generationWord{at: at, hash: spec.Generations[reached-1]})
			at += native.Word
		}
		d.at = append(d.at, at)
		at += native.Word
	}
	if reached != len(spec.Generations) {
		panic(fmt.Sprintf("guatiao: %s: the slots reach generation %d, and the kind holds %d generation hashes",
			spec.Name, reached, len(spec.Generations)))
	}
	d.size = at
	d.floor = at
	if len(d.words) > 0 {
		d.floor = d.words[0].at
	}
	return d
}

// endOf is where generation g (from 1) ends: where the next one's word
// starts, or the whole table.
func (d *kindDesc) endOf(g int) uintptr {
	if g < len(d.words) {
		return d.words[g].at
	}
	return d.size
}

// declared is how many of the kind's generations the table declares,
// counting no further than this side's own, reading no more than reach
// bytes (at least floor). A size ending inside a generation, a word
// holding another hash, and a word of 0 beside a filled slot are refused;
// a word of 0 with every slot of its generation null is a generation not
// offered.
func (d *kindDesc) declared(table unsafe.Pointer, reach uintptr) (int, error) {
	if len(d.words) == 0 {
		return 1, nil
	}
	if reach < d.size && reach != d.floor {
		ends := []string{strconv.FormatUint(uint64(d.floor), 10)}
		ok := false
		for g := 1; g <= len(d.words); g++ {
			ok = ok || d.endOf(g) == reach
			ends = append(ends, strconv.FormatUint(uint64(d.endOf(g)), 10))
		}
		if !ok {
			last := ends[len(ends)-1]
			return 0, &FloorMismatch{Message: fmt.Sprintf("the %s table is %d bytes, which is where no generation of the kind ends: %s or %s bytes, or more than %s",
				d.spec.Name, reach, strings.Join(ends[:len(ends)-1], ", "), last, last)}
		}
	}
	declared := 1
	for i, w := range d.words {
		g, end := i+1, d.endOf(i+1)
		if reach < end {
			break
		}
		switch found := native.Uintptr(unsafe.Add(table, w.at)); {
		case found == uintptr(w.hash):
			declared = g + 1
		case found != 0:
			return 0, &FloorMismatch{Message: fmt.Sprintf("generation %d of `%s` was built from another declaration (%#010x, expected %#010x)",
				g, d.spec.Name, found, w.hash)}
		default:
			for at := w.at + native.Word; at < end; at += native.Word {
				if native.Uintptr(unsafe.Add(table, at)) != 0 {
					return 0, &FloorMismatch{Message: fmt.Sprintf("generation %d of `%s` fills a slot and its hash word is 0: a table offering a generation writes its hash there",
						g, d.spec.Name)}
				}
			}
		}
	}
	return declared, nil
}

func (d *kindDesc) slotIndex(name string) int {
	for i, s := range d.spec.Slots {
		if s.Name == name {
			return i
		}
	}
	return -1
}

// AnyKind is any *Kind[R]: what a provider names among its options, and
// what generated code passes for an object kind.
type AnyKind interface {
	desc() *kindDesc
	applyProvider(*providerSpec)
}

// Kind is a kind's descriptor, as guatiao-kind generates it: R is the
// generated Remote type, which implements the kind's interfaces.
type Kind[R any] struct {
	d    *kindDesc
	wrap func(Remote) R
}

// KindFloorHash is the floor hash of a kind born outside Rust, computed by
// the library from its description: kind is one kind as a kinds document
// holds it, as JSON, whose "object" and "slots" are read and whose other
// keys are not. A trait declaring the same slots has the same hash. An
// *Error with ErrBadValue names what in kind is not a description.
func KindFloorHash(kind []byte) (uint32, error) {
	lib, err := core()
	if err != nil {
		return 0, err
	}
	why := native.Calloc(native.SizeValue)
	defer func() {
		native.ValueFree(why)
		native.Free(why)
	}()
	var out uint32
	if status := native.KindFloorHash(string(kind), lib.Alloc(), &out, why); status != native.OK {
		message := ""
		if native.Tag(why) == native.TagString {
			message = native.TextOf(why)
		}
		return 0, check(status, message)
	}
	return out, nil
}

// KindGenerationHash is the hash of one generation of a kind that grew,
// computed by the library from its description as KindFloorHash reads it:
// generation 0 is the floor hash, and generation n what the word starting
// the nth generation holds. An *Error with ErrNotFound for a generation
// past the last one the slots reach, with ErrBadValue for kind not being a
// description.
func KindGenerationHash(kind []byte, generation uint32) (uint32, error) {
	lib, err := core()
	if err != nil {
		return 0, err
	}
	why := native.Calloc(native.SizeValue)
	defer func() {
		native.ValueFree(why)
		native.Free(why)
	}()
	var out uint32
	if status := native.KindGenerationHash(string(kind), generation, lib.Alloc(), &out, why); status != native.OK {
		message := ""
		if native.Tag(why) == native.TagString {
			message = native.TextOf(why)
		}
		return 0, check(status, message)
	}
	return out, nil
}

// NewKind is the descriptor of spec, whose remotes wrap answers. Code
// guatiao-kind generates calls it; nothing else needs to.
func NewKind[R any](spec KindSpec, wrap func(Remote) R) *Kind[R] {
	return &Kind[R]{d: newKindDesc(spec), wrap: wrap}
}

func (k *Kind[R]) desc() *kindDesc { return k.d }

// Name is the kind's name, as a provider's kinds list it.
func (k *Kind[R]) Name() string { return k.d.spec.Name }

// FloorHash is the header's <table>_FLOOR_HASH.
func (k *Kind[R]) FloorHash() uint32 { return k.d.spec.FloorHash }

// TableSize is the size of this kind's whole table.
func (k *Kind[R]) TableSize() uintptr { return k.d.size }

// Generations is the hash of each of the kind's generations after the
// first: none for a kind that never grew.
func (k *Kind[R]) Generations() []uint32 { return append([]uint32(nil), k.d.spec.Generations...) }

// Bind is the provider under key as this kind: a remote calling its table
// with its own instance. ErrNotFound when it serves no table for the
// kind, a *FloorMismatch when its table is not the one this kind
// describes. Valid while the library is: until it is unloaded or, once
// retired, collected.
func (k *Kind[R]) Bind(reg *Registry, key string) (R, error) {
	var zero R
	t, err := reg.ProviderTable(key, k.d.spec.Name)
	if err != nil {
		return zero, err
	}
	return k.BindTable(t.Pointer, t.Size, t.Ctx)
}

// BindInstance is an instance a registry built, as this kind. Valid until
// the instance is closed.
func (k *Kind[R]) BindInstance(i *Instance) (R, error) {
	var zero R
	if i == nil || i.closed.Load() {
		return zero, ErrClosed
	}
	t, err := i.reg.ProviderTable(i.key, k.d.spec.Name)
	if err != nil {
		return zero, err
	}
	return k.BindTable(t.Pointer, t.Size, i.ctx)
}

// BindTable is any table of this kind, over ctx: the primitive the other
// binds go through.
func (k *Kind[R]) BindTable(table unsafe.Pointer, size, ctx uintptr) (R, error) {
	var zero R
	r, err := newRemote(k.d, table, size, ctx, false, nil)
	if err != nil {
		return zero, err
	}
	return k.wrap(r), nil
}

// ---- Remote -----------------------------------------------------------------

// Remote is a caller's handle on a table: what each generated remote
// embeds. For an object this side owns, Destroy destroys it once; for a
// provider's table, or an object lent for a call, it does nothing.
type Remote struct{ r *remoteState }

type remoteState struct {
	kind  *kindDesc
	table unsafe.Pointer
	size  uintptr
	ctx   uintptr
	// What both the holder and the table's header say it holds: nothing
	// past it is read.
	reach       uintptr
	generations int
	owned       bool
	closed      atomic.Bool
	open        func() bool
	cleanup     runtime.Cleanup
}

type rawObject struct {
	table unsafe.Pointer
	size  uintptr
	ctx   uintptr
}

func (o rawObject) destroy(kind *kindDesc) {
	if o.table == nil || o.size < native.SizeKindHeader+native.Word {
		return
	}
	if fn := native.SlotAt(o.table, native.SizeKindHeader); fn != nil {
		native.CallDestroy(fn, o.ctx)
	}
}

func newRemote(d *kindDesc, table unsafe.Pointer, size, ctx uintptr, owned bool, open func() bool) (Remote, error) {
	if table == nil {
		return Remote{}, &FloorMismatch{Message: "no " + d.spec.Name + " table"}
	}
	declared, hash := native.TableHeader(table)
	reach := min(size, uintptr(declared))
	if reach < d.floor {
		return Remote{}, &FloorMismatch{Message: fmt.Sprintf("the %s table is %d bytes, smaller than the kind's %d", d.spec.Name, reach, d.floor)}
	}
	if hash != d.spec.FloorHash {
		return Remote{}, &FloorMismatch{Message: fmt.Sprintf("the table's floor hash %d is not the %s kind's %d", hash, d.spec.Name, d.spec.FloorHash)}
	}
	generations, err := d.declared(table, reach)
	if err != nil {
		return Remote{}, err
	}
	rs := &remoteState{kind: d, table: table, size: size, ctx: ctx, reach: reach, generations: generations, owned: owned, open: open}
	if owned {
		raw := rawObject{table: table, size: size, ctx: ctx}
		rs.cleanup = runtime.AddCleanup(rs, func(o rawObject) { o.destroy(d) }, raw)
	}
	return Remote{r: rs}, nil
}

func (r Remote) check() error {
	if r.r == nil {
		return &Error{Status: NullArgument, Message: "no table"}
	}
	if r.r.closed.Load() {
		return ErrClosed
	}
	if r.r.open != nil && !r.r.open() {
		return ErrClosed
	}
	return nil
}

// slotFn is slot i's function: nil for one the table leaves null or ends
// before.
func (r Remote) slotFn(i int) unsafe.Pointer {
	at := r.r.kind.at[i]
	if at+native.Word > r.r.reach {
		return nil
	}
	return native.SlotAt(r.r.table, at)
}

// Has reports whether the table fills the slot the header calls name: no
// for one it leaves null, and for one of a generation the table was built
// before.
func (r Remote) Has(name string) bool {
	if r.check() != nil {
		return false
	}
	i := r.r.kind.slotIndex(name)
	return i >= 0 && r.slotFn(i) != nil
}

// Generations is how many of the kind's generations the table declares,
// counting no further than this side's own: 1 for one built as the kind
// was born, n + 1 when n is the last it offers.
func (r Remote) Generations() int {
	if r.r == nil {
		return 0
	}
	return r.r.generations
}

// Kind is the kind's name.
func (r Remote) Kind() string {
	if r.r == nil {
		return ""
	}
	return r.r.kind.spec.Name
}

// Table is the table, its size and the ctx its slots take.
func (r Remote) Table() Table {
	if r.r == nil {
		return Table{}
	}
	return Table{Pointer: r.r.table, Size: r.r.size, Ctx: r.r.ctx}
}

// Destroy ends an object this side owns, once; for anything else it
// does nothing. It answers nil.
func (r Remote) Destroy() error {
	if r.r == nil || !r.r.owned || !r.r.closed.CompareAndSwap(false, true) {
		return nil
	}
	r.r.cleanup.Stop()
	rawObject{table: r.r.table, size: r.r.size, ctx: r.r.ctx}.destroy(r.r.kind)
	return nil
}

// Destroyed reports whether the object was destroyed or handed over.
func (r Remote) Destroyed() bool { return r.r == nil || r.r.closed.Load() }

func (r Remote) guatiaoRemote() Remote { return r }

// remoteCarrier is anything embedding a Remote: every generated remote.
type remoteCarrier interface{ guatiaoRemote() Remote }

// giveUp hands an owned object over: from now on it is someone else's.
func (r Remote) giveUp() (rawObject, error) {
	if err := r.check(); err != nil {
		return rawObject{}, err
	}
	if !r.r.owned {
		return rawObject{}, &Error{Status: WrongKind, Message: "only an object this side owns can be handed over; this one is lent or a provider's"}
	}
	if !r.r.closed.CompareAndSwap(false, true) {
		return rawObject{}, ErrClosed
	}
	r.r.cleanup.Stop()
	return rawObject{table: r.r.table, size: r.r.size, ctx: r.r.ctx}, nil
}

// Table is a provider's table for one kind: its address, its size and
// the ctx its slots take. Pointer is nil when there is none.
type Table struct {
	Pointer unsafe.Pointer
	Size    uintptr
	Ctx     uintptr
}

// ---- serving a table over Go values -------------------------------------------

// tableFor is the table serving d through what t implements, built on
// first use and kept for the process: each slot t has, nil for the rest,
// and every later generation's word holding its hash.
func (d *kindDesc) tableFor(t reflect.Type) (unsafe.Pointer, error) {
	if found, ok := d.tables.Load(t); ok {
		return found.(unsafe.Pointer), nil
	}
	var missing []string
	slots := make([]unsafe.Pointer, 0, len(d.spec.Slots)+len(d.words)+1)
	if d.spec.Object {
		slots = append(slots, native.ObjectDestroy())
	}
	words := map[int]uintptr{}
	for i, s := range d.spec.Slots {
		if s.Since > 0 && (i == 0 || d.spec.Slots[i-1].Since != s.Since) {
			words[len(slots)] = uintptr(d.spec.Generations[s.Since-1])
			slots = append(slots, nil)
		}
		has := s.Iface != nil && t.Implements(s.Iface)
		if !has && s.Required {
			missing = append(missing, s.Name)
		}
		if has {
			slots = append(slots, s.Serve)
		} else {
			slots = append(slots, nil)
		}
	}
	if len(missing) > 0 {
		return nil, &Error{Status: WrongKind, Message: fmt.Sprintf("%s does not implement %s, which the %s kind requires", t, strings.Join(missing, ", "), d.spec.Name)}
	}
	table := native.NewTable(d.spec.FloorHash, slots, words)
	actual, _ := d.tables.LoadOrStore(t, table)
	return actual.(unsafe.Pointer), nil
}

// serveObject is x as an object of d: a table over its methods and a ctx
// naming it, held until released.
func serveObject(d *kindDesc, x any) (rawObject, error) {
	if x == nil {
		return rawObject{}, &Error{Status: NullArgument, Message: "no object implementing " + d.spec.Name}
	}
	table, err := d.tableFor(reflect.TypeOf(x))
	if err != nil {
		return rawObject{}, err
	}
	return rawObject{table: table, size: d.size, ctx: hold(x, true)}, nil
}
