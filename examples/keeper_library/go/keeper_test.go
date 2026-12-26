// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package keeperkind

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"testing"

	guatiao "github.com/Boriken-Dev/guatiao/bindings/go/guatiao"
)

// The document and the glue are what guatiao-kind writes from the
// interface; the document is byte for byte the keeper kind the Dart suite
// generates its own from.
func TestTheDocumentAndTheGlueAreCurrent(t *testing.T) {
	out, err := exec.Command("go", "run", "github.com/Boriken-Dev/guatiao/bindings/go/guatiao/cmd/guatiao-kind",
		"-document", "../keeper.kinds.json", "-check").CombinedOutput()
	if err != nil {
		t.Fatalf("%v\n%s", err, out)
	}
	ours, err := os.ReadFile("../keeper.kinds.json")
	if err != nil {
		t.Fatal(err)
	}
	dart, err := os.ReadFile(filepath.Join("..", "..", "..", "bindings", "dart", "guatiao", "test", "fixtures", "keeper.kinds.json"))
	if err != nil {
		t.Fatal(err)
	}
	if string(ours) != string(dart) {
		t.Fatal("keeper.kinds.json is not the Dart suite's keeper kind")
	}
}

// says is a keeper served from Go.
type says struct{}

var _ Keeper = says{}

func describe(r guatiao.Ref) string {
	v, _ := r.Any()
	return fmt.Sprintf("%s %v", r.Tag(), v)
}

func (says) Keep(value guatiao.Ref) (string, error) { return describe(value), nil }

func (says) KeepIf(value guatiao.Ref) (string, error) {
	if value.IsZero() {
		return "nothing", nil
	}
	return describe(value), nil
}

func TestTheZeroRefIsANullValueAndNoValueOnlyWhereTheSlotIsNullable(t *testing.T) {
	if os.Getenv("GUATIAO_LIBRARY") == "" {
		os.Setenv("GUATIAO_LIBRARY", filepath.Join("..", "..", "..", "target", "debug"))
	}
	reg, err := guatiao.NewRegistry("keeper-host", "0.1")
	if err != nil {
		t.Fatal(err)
	}
	defer reg.Close()
	lib, err := guatiao.LibraryOf(
		guatiao.Single("says", says{}, KeeperKind),
		guatiao.LibraryID("go_keeper"),
		guatiao.LibraryVersion("0.1.0"),
	)
	if err != nil {
		t.Fatal(err)
	}
	defer lib.Close()
	if _, err := reg.RegisterLibrary(lib); err != nil {
		t.Fatal(err)
	}
	keeper, err := KeeperKind.Bind(reg, "go_keeper_says")
	if err != nil {
		t.Fatal(err)
	}
	three, err := guatiao.NewValue(3)
	if err != nil {
		t.Fatal(err)
	}
	defer three.Close()
	null, err := guatiao.NewValue(nil)
	if err != nil {
		t.Fatal(err)
	}
	defer null.Close()
	nullTag := null.Tag()
	for _, c := range []struct {
		name string
		call func() (string, error)
		want string
	}{
		{"keep(nothing)", func() (string, error) { return keeper.Keep(guatiao.Ref{}) }, fmt.Sprintf("%s <nil>", nullTag)},
		{"keep(3)", func() (string, error) { return keeper.Keep(three.Ref) }, describe(three.Ref)},
		{"keep_if(nothing)", func() (string, error) { return keeper.KeepIf(guatiao.Ref{}) }, "nothing"},
		{"keep_if(null)", func() (string, error) { return keeper.KeepIf(null.Ref) }, fmt.Sprintf("%s <nil>", nullTag)},
		{"keep_if(3)", func() (string, error) { return keeper.KeepIf(three.Ref) }, describe(three.Ref)},
	} {
		got, err := c.call()
		if err != nil || got != c.want {
			t.Errorf("%s = %q, %v; want %q", c.name, got, err, c.want)
		}
	}
	if nullTag != guatiao.TagNull {
		t.Fatalf("a nil value is %s", nullTag)
	}
}
