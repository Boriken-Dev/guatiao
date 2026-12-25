// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package shelfkind

import (
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"reflect"
	"runtime"
	"strings"
	"testing"
	"unsafe"

	guatiao "github.com/Boriken-Dev/guatiao/bindings/go/guatiao"
	"github.com/Boriken-Dev/guatiao/examples/internal/shelfcaller"
	shelfkindborn "github.com/Boriken-Dev/guatiao/examples/shelf_kind/born/go"
)

// The glue is what guatiao-kind writes from the kinds' description and the
// interfaces.
func TestTheGlueIsCurrent(t *testing.T) {
	out, err := exec.Command("go", "run", "github.com/Boriken-Dev/guatiao/bindings/go/guatiao/cmd/guatiao-kind",
		"-description", "../include/shelf_kind.kinds.json", "-check").CombinedOutput()
	if err != nil {
		t.Fatalf("%v\n%s", err, out)
	}
}

// workspace is where the workspace's libraries are: GUATIAO_LIBRARY when it
// names a directory, the directory of the file it names, else the
// workspace's debug build.
func workspace() string {
	if named := os.Getenv("GUATIAO_LIBRARY"); named != "" {
		if info, err := os.Stat(named); err == nil && !info.IsDir() {
			return filepath.Dir(named)
		}
		return named
	}
	return filepath.Join("..", "..", "..", "target", "debug")
}

func libName(base string) string {
	switch runtime.GOOS {
	case "windows":
		return base + ".dll"
	case "darwin":
		return "lib" + base + ".dylib"
	}
	return "lib" + base + ".so"
}

func TestMain(m *testing.M) {
	if os.Getenv("GUATIAO_LIBRARY") == "" {
		os.Setenv("GUATIAO_LIBRARY", workspace())
	}
	os.Exit(m.Run())
}

var items = []string{"apple", "pear", "fig"}

// twice is what a basket offering put alone is told.
var twice = []string{"apple", "apple", "pear", "pear", "fig", "fig"}

// many is what a basket offering put_many is told.
var many = []string{"apple*2", "pear*2", "fig*2"}

// ---- reading a table --------------------------------------------------------

const word = unsafe.Sizeof(uintptr(0))

// full is a shelf serving every slot.
type full struct{}

func (full) Count() (uint64, error) { return 3, nil }
func (full) Pack(b Basket) (uint64, error) {
	b.Destroy()
	return 0, nil
}
func (full) Capacity() (uint64, error) { return 12, nil }

// countsOnly is a shelf after the kind grew that serves no capacity.
type countsOnly struct{}

func (countsOnly) Count() (uint64, error) { return 3, nil }
func (countsOnly) Pack(b Basket) (uint64, error) {
	b.Destroy()
	return 0, nil
}

// served registers a Go library serving x as the grown shelf, and answers
// its table and a registry to close.
func served(t *testing.T, x any) (*guatiao.Registry, guatiao.Table) {
	t.Helper()
	reg, err := guatiao.NewRegistry("go-generations", "0.1")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { reg.Close() })
	lib, err := guatiao.LibraryOf(guatiao.Single("shelf", x, ShelfKind),
		guatiao.LibraryID("go_table"), guatiao.LibraryVersion("0.1.0"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { lib.Close() })
	if _, err := reg.RegisterLibrary(lib); err != nil {
		t.Fatal(err)
	}
	table, err := reg.ProviderTable("go_table_shelf", "shelf")
	if err != nil {
		t.Fatal(err)
	}
	return reg, table
}

// tableCopy is a copy of table, extra words longer, its header saying so.
type tableCopy struct{ words []uintptr }

func copyOf(table guatiao.Table, extra int) *tableCopy {
	n := int(table.Size/word) + extra
	c := &tableCopy{words: make([]uintptr, n)}
	copy(c.words, unsafe.Slice((*uintptr)(table.Pointer), table.Size/word))
	c.setSize(uintptr(n) * word)
	return c
}

func (c *tableCopy) ptr() unsafe.Pointer { return unsafe.Pointer(&c.words[0]) }
func (c *tableCopy) size() uintptr       { return uintptr(len(c.words)) * word }

// setSize writes the header's struct_size.
func (c *tableCopy) setSize(n uintptr) { *(*uint32)(c.ptr()) = uint32(n) }

// at is the word at byte offset off.
func (c *tableCopy) at(off uintptr) *uintptr { return &c.words[off/word] }

// floor is where generation 0 of the grown shelf ends: its header, count
// and pack; generation 1's word follows, then capacity.
var floor = 8 + 2*word

func TestTheTableServedFromGoHoldsEveryGenerationsWord(t *testing.T) {
	_, table := served(t, full{})
	if table.Size != ShelfKind.TableSize() || table.Size != floor+2*word {
		t.Fatalf("a table of %d bytes, the kind's %d", table.Size, ShelfKind.TableSize())
	}
	c := copyOf(table, 0)
	if *c.at(floor) != 2999282920 {
		t.Fatalf("generation 1's word holds %d", *c.at(floor))
	}
	shelf, err := ShelfKind.BindTable(c.ptr(), c.size(), table.Ctx)
	if err != nil {
		t.Fatal(err)
	}
	if shelf.Generations() != 2 || !shelf.Has("capacity") {
		t.Fatalf("generations %d, capacity %t", shelf.Generations(), shelf.Has("capacity"))
	}
	if got, err := shelf.Capacity(); err != nil || got != 12 {
		t.Fatalf("capacity = %d, %v", got, err)
	}
	runtime.KeepAlive(c)
}

func TestATableEndingBeforeAGenerationLacksItsSlots(t *testing.T) {
	_, table := served(t, full{})
	c := copyOf(table, 0)
	c.setSize(floor)
	shelf, err := ShelfKind.BindTable(c.ptr(), c.size(), table.Ctx)
	if err != nil {
		t.Fatal(err)
	}
	if shelf.Generations() != 1 || !shelf.Has("count") || shelf.Has("capacity") {
		t.Fatalf("generations %d, capacity %t", shelf.Generations(), shelf.Has("capacity"))
	}
	if _, err := shelf.Capacity(); !errors.Is(err, guatiao.ErrUnsupported) || !strings.Contains(err.Error(), "has no capacity") {
		t.Fatalf("capacity past the table: %v", err)
	}
	if got, err := shelf.Count(); err != nil || got != 3 {
		t.Fatalf("count = %d, %v", got, err)
	}
	// The holder's size bounds the reading as the header's does: the
	// smaller wins.
	c.setSize(c.size())
	shelf, err = ShelfKind.BindTable(c.ptr(), floor, table.Ctx)
	if err != nil || shelf.Generations() != 1 || shelf.Has("capacity") {
		t.Fatalf("a holder saying %d bytes: %v", floor, err)
	}
	runtime.KeepAlive(c)
}

func TestAWordOf0BesideNullSlotsIsAGenerationNotOffered(t *testing.T) {
	_, table := served(t, full{})
	c := copyOf(table, 0)
	*c.at(floor), *c.at(floor + word) = 0, 0
	shelf, err := ShelfKind.BindTable(c.ptr(), c.size(), table.Ctx)
	if err != nil {
		t.Fatal(err)
	}
	if shelf.Generations() != 1 || shelf.Has("capacity") {
		t.Fatalf("generations %d, capacity %t", shelf.Generations(), shelf.Has("capacity"))
	}
	runtime.KeepAlive(c)
}

func TestAWordOf0BesideAFilledSlotIsRefusedNamingTheGeneration(t *testing.T) {
	_, table := served(t, full{})
	c := copyOf(table, 0)
	*c.at(floor) = 0
	_, err := ShelfKind.BindTable(c.ptr(), c.size(), table.Ctx)
	var mismatch *guatiao.FloorMismatch
	if !errors.As(err, &mismatch) || !strings.Contains(err.Error(), "generation 1 of `shelf` fills a slot and its hash word is 0") {
		t.Fatalf("a filled slot with no word: %v", err)
	}
	runtime.KeepAlive(c)
}

func TestAWordHoldingAnotherHashIsRefusedNamingTheGeneration(t *testing.T) {
	_, table := served(t, full{})
	c := copyOf(table, 0)
	*c.at(floor) = 7
	_, err := ShelfKind.BindTable(c.ptr(), c.size(), table.Ctx)
	var mismatch *guatiao.FloorMismatch
	if !errors.As(err, &mismatch) || !strings.Contains(err.Error(), "generation 1 of `shelf` was built from another declaration") {
		t.Fatalf("another hash: %v", err)
	}
	runtime.KeepAlive(c)
}

func TestASizeEndingInsideAGenerationIsRefusedNamingTheSizes(t *testing.T) {
	_, table := served(t, full{})
	c := copyOf(table, 0)
	inside := floor + word
	_, err := ShelfKind.BindTable(c.ptr(), inside, table.Ctx)
	want := fmt.Sprintf("is %d bytes, which is where no generation of the kind ends: %d or %d bytes", inside, floor, floor+2*word)
	if err == nil || !strings.Contains(err.Error(), want) {
		t.Fatalf("a size inside generation 1: %v", err)
	}
	runtime.KeepAlive(c)
}

func TestANewerTableIsTakenAndNothingPastThisSidesGenerationsIsRead(t *testing.T) {
	_, table := served(t, full{})
	// Generation 2's word and slot, past what this side knows: whatever
	// they hold, nothing reads them.
	c := copyOf(table, 2)
	whole := ShelfKind.TableSize()
	*c.at(whole), *c.at(whole + word) = 0xDEAD, 1
	shelf, err := ShelfKind.BindTable(c.ptr(), c.size(), table.Ctx)
	if err != nil {
		t.Fatal(err)
	}
	if got, err := shelf.Capacity(); shelf.Generations() != 2 || err != nil || got != 12 {
		t.Fatalf("generations %d, capacity %d, %v", shelf.Generations(), got, err)
	}
	older, err := shelfkindborn.ShelfKind.BindTable(c.ptr(), c.size(), table.Ctx)
	if err != nil {
		t.Fatal(err)
	}
	if got, err := older.Count(); older.Generations() != 1 || err != nil || got != 3 {
		t.Fatalf("generations %d, count %d, %v", older.Generations(), got, err)
	}
	if older.Has("capacity") {
		t.Fatal("a slot past the reader's own is no slot of its")
	}
	runtime.KeepAlive(c)
}

func TestASlotLeftNullInAGenerationOfferedIsAbsent(t *testing.T) {
	_, table := served(t, countsOnly{})
	c := copyOf(table, 0)
	if *c.at(floor) != 2999282920 || *c.at(floor + word) != 0 {
		t.Fatalf("word %d, slot %#x", *c.at(floor), *c.at(floor + word))
	}
	shelf, err := ShelfKind.BindTable(c.ptr(), c.size(), table.Ctx)
	if err != nil {
		t.Fatal(err)
	}
	if shelf.Generations() != 2 || shelf.Has("capacity") {
		t.Fatalf("generations %d, capacity %t", shelf.Generations(), shelf.Has("capacity"))
	}
	if _, err := shelf.Capacity(); !errors.Is(err, guatiao.ErrUnsupported) {
		t.Fatalf("capacity left null: %v", err)
	}
	runtime.KeepAlive(c)
}

func TestAKindThatNeverGrewIsServedAsItWas(t *testing.T) {
	if got := shelfkindborn.ShelfKind.TableSize(); got != floor {
		t.Fatalf("the born shelf's table is %d bytes", got)
	}
	if len(shelfkindborn.ShelfKind.Generations()) != 0 || len(shelfkindborn.BasketKind.Generations()) != 0 {
		t.Fatal("a kind that never grew holds generation hashes")
	}
	if !reflect.DeepEqual(ShelfKind.Generations(), []uint32{2999282920}) ||
		!reflect.DeepEqual(BasketKind.Generations(), []uint32{2973962051}) {
		t.Fatalf("%v, %v", ShelfKind.Generations(), BasketKind.Generations())
	}
}

// ---- a host at each generation over a library at each -----------------------

// recording is a basket the host hands over, offering put alone.
type recording struct{ told *[]string }

func (r recording) Put(item string) error {
	*r.told = append(*r.told, item)
	return nil
}

func (r recording) Destroy() error { return nil }

// recordingMany offers put_many too.
type recordingMany struct{ recording }

func (r recordingMany) PutMany(item string, times uint64) error {
	*r.told = append(*r.told, fmt.Sprintf("%s*%d", item, times))
	return nil
}

func shelves(t *testing.T) *guatiao.Registry {
	t.Helper()
	reg, err := guatiao.NewRegistry("go-generations", "0.1")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { reg.Close() })
	if _, err := reg.ScanDir(workspace(), guatiao.Rules("kind=shelf")); err != nil {
		t.Fatal(err)
	}
	return reg
}

const (
	grownLibrary = "shelf_library_pantry"
	bornLibrary  = "shelf_library_born_pantry"
)

func TestAHostAfterTheKindGrewOverALibraryAfterIt(t *testing.T) {
	shelf, err := ShelfKind.Bind(shelves(t), grownLibrary)
	if err != nil {
		t.Fatal(err)
	}
	if got, err := shelf.Capacity(); shelf.Generations() != 2 || !shelf.Has("capacity") || err != nil || got != 12 {
		t.Fatalf("generations %d, capacity %d, %v", shelf.Generations(), got, err)
	}
	var told []string
	if n, err := shelf.Pack(recordingMany{recording{&told}}); err != nil || n != 6 || !reflect.DeepEqual(told, many) {
		t.Fatalf("pack = %d, %v: %v", n, err, told)
	}
	// A basket of the grown kind without put_many offers generation 1 with
	// its slot null: the library's default body puts the items one at a time.
	told = nil
	if n, err := shelf.Pack(recording{&told}); err != nil || n != 6 || !reflect.DeepEqual(told, twice) {
		t.Fatalf("pack = %d, %v: %v", n, err, told)
	}
}

func TestAHostAfterTheKindGrewOverALibraryBeforeIt(t *testing.T) {
	shelf, err := ShelfKind.Bind(shelves(t), bornLibrary)
	if err != nil {
		t.Fatal(err)
	}
	if shelf.Generations() != 1 || shelf.Has("capacity") {
		t.Fatalf("generations %d, capacity %t", shelf.Generations(), shelf.Has("capacity"))
	}
	if _, err := shelf.Capacity(); !errors.Is(err, guatiao.ErrUnsupported) || !strings.Contains(err.Error(), "has no capacity") {
		t.Fatalf("capacity of an older library: %v", err)
	}
	var told []string
	if n, err := shelf.Pack(recordingMany{recording{&told}}); err != nil || n != 6 || !reflect.DeepEqual(told, twice) {
		t.Fatalf("the older library knows put alone: %d, %v: %v", n, err, told)
	}
}

// bornRecording is a basket of the kind as it was born.
type bornRecording struct{ told *[]string }

func (r bornRecording) Put(item string) error {
	*r.told = append(*r.told, item)
	return nil
}

func (r bornRecording) Destroy() error { return nil }

func TestAHostBeforeTheKindGrewOverALibraryAfterIt(t *testing.T) {
	shelf, err := shelfkindborn.ShelfKind.Bind(shelves(t), grownLibrary)
	if err != nil {
		t.Fatal(err)
	}
	if got, err := shelf.Count(); shelf.Generations() != 1 || err != nil || got != 3 {
		t.Fatalf("generations %d, count %d, %v", shelf.Generations(), got, err)
	}
	// The library's put_many finds the basket lacking it and runs its
	// default body, through put.
	var told []string
	if n, err := shelf.Pack(bornRecording{&told}); err != nil || n != 6 || !reflect.DeepEqual(told, twice) {
		t.Fatalf("pack = %d, %v: %v", n, err, told)
	}
}

func TestAHostBeforeTheKindGrewOverALibraryBeforeIt(t *testing.T) {
	shelf, err := shelfkindborn.ShelfKind.Bind(shelves(t), bornLibrary)
	if err != nil {
		t.Fatal(err)
	}
	if got, err := shelf.Count(); shelf.Generations() != 1 || err != nil || got != 3 {
		t.Fatalf("generations %d, count %d, %v", shelf.Generations(), got, err)
	}
	var told []string
	if n, err := shelf.Pack(bornRecording{&told}); err != nil || n != 6 || !reflect.DeepEqual(told, twice) {
		t.Fatalf("pack = %d, %v: %v", n, err, told)
	}
}

// ---- a shelf written in Go, read by Rust at each generation ------------------

// seen is what a basket looked like to each Go shelf's pack: how many
// generations it declares, and whether it offers put_many.
type seen struct {
	generations int
	many        bool
}

type remoteView interface {
	Generations() int
	Has(name string) bool
}

// pantry is a shelf after the kind grew, packing through put_many where
// the basket it is handed offers it.
type pantry struct{ saw *[]seen }

func (p pantry) Count() (uint64, error) { return uint64(len(items)), nil }

func (p pantry) Pack(basket Basket) (uint64, error) {
	defer basket.Destroy()
	view := basket.(remoteView)
	many := view.Has("put_many")
	*p.saw = append(*p.saw, seen{view.Generations(), many})
	for _, item := range items {
		if many {
			if err := basket.(ManyPutter).PutMany(item, 2); err != nil {
				return 0, err
			}
			continue
		}
		for range 2 {
			if err := basket.Put(item); err != nil {
				return 0, err
			}
		}
	}
	return uint64(2 * len(items)), nil
}

// capped offers capacity too.
type capped struct{ pantry }

func (capped) Capacity() (uint64, error) { return 12, nil }

// bornPantry is a shelf of the kind as it was born.
type bornPantry struct{ saw *[]seen }

func (p bornPantry) Count() (uint64, error) { return uint64(len(items)), nil }

func (p bornPantry) Pack(basket shelfkindborn.Basket) (uint64, error) {
	defer basket.Destroy()
	*p.saw = append(*p.saw, seen{basket.(remoteView).Generations(), false})
	for _, item := range items {
		for range 2 {
			if err := basket.Put(item); err != nil {
				return 0, err
			}
		}
	}
	return uint64(2 * len(items)), nil
}

// goShelves is a registry holding a Go library of three shelves: capped
// and uncapped after the kind grew, and one as it was born.
func goShelves(t *testing.T, saw *[]seen) *guatiao.Registry {
	t.Helper()
	reg, err := guatiao.NewRegistry("go-generations", "0.1")
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { reg.Close() })
	lib, err := guatiao.LibraryOf(
		guatiao.Single("capped", capped{pantry{saw}}, ShelfKind),
		guatiao.Single("uncapped", pantry{saw}, ShelfKind),
		guatiao.Single("born", bornPantry{saw}, shelfkindborn.ShelfKind),
		guatiao.LibraryID("go_shelves"), guatiao.LibraryVersion("0.1.0"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { lib.Close() })
	if _, err := reg.RegisterLibrary(lib); err != nil {
		t.Fatal(err)
	}
	return reg
}

// shelfReport is the report shelf_caller answers.
type shelfReport struct {
	Generations int64    `guatiao:"generations"`
	Count       int64    `guatiao:"count"`
	Packed      int64    `guatiao:"packed"`
	Told        []string `guatiao:"told"`
	Capacity    *int64   `guatiao:"capacity"`
}

func rustReads(t *testing.T, reg *guatiao.Registry, key string, born bool) shelfReport {
	t.Helper()
	caller, err := shelfcaller.Open(filepath.Join(workspace(), libName("shelf_caller")))
	if err != nil {
		t.Fatal(err)
	}
	report, err := caller.Run(reg.Host(), key, born)
	if err != nil {
		t.Fatal(err)
	}
	defer report.Close()
	var got shelfReport
	if err := report.Decode(&got); err != nil {
		t.Fatal(err)
	}
	return got
}

// report is what shelf_caller answers of a shelf of three items packed
// twice each.
func report(generations int64, told []string, capacity *int64) shelfReport {
	return shelfReport{Generations: generations, Count: 3, Packed: 6, Told: told, Capacity: capacity}
}

var twelve = int64(12)

func TestRustAfterTheKindGrewReadsAGoShelfAtEachGeneration(t *testing.T) {
	var saw []seen
	reg := goShelves(t, &saw)
	for _, c := range []struct {
		key  string
		want shelfReport
	}{
		{"go_shelves_capped", report(2, many, &twelve)},
		{"go_shelves_uncapped", report(2, many, nil)},
		{"go_shelves_born", report(1, twice, nil)},
	} {
		if got := rustReads(t, reg, c.key, false); !reflect.DeepEqual(got, c.want) {
			t.Errorf("%s: %+v, want %+v", c.key, got, c.want)
		}
	}
	// The basket Rust hands over offers put_many; a shelf built before the
	// kind grew reads it as its own generation.
	if want := []seen{{2, true}, {2, true}, {1, false}}; !reflect.DeepEqual(saw, want) {
		t.Fatalf("the shelves saw %v", saw)
	}
}

func TestRustBeforeTheKindGrewReadsAGoShelfAtEachGeneration(t *testing.T) {
	var saw []seen
	reg := goShelves(t, &saw)
	for _, key := range []string{"go_shelves_capped", "go_shelves_born"} {
		if got, want := rustReads(t, reg, key, true), report(1, twice, nil); !reflect.DeepEqual(got, want) {
			t.Errorf("%s: %+v, want %+v", key, got, want)
		}
	}
	// The basket was built before put_many: the grown shelf asks, is told
	// no, and puts the items one at a time.
	if want := []seen{{1, false}, {1, false}}; !reflect.DeepEqual(saw, want) {
		t.Fatalf("the shelves saw %v", saw)
	}
}
