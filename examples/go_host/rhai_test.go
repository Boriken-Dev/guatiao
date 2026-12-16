// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package main

// A slot served in Go, called by a script on its engine's own thread.

import (
	"errors"
	"os"
	"path/filepath"
	"reflect"
	"runtime"
	"testing"

	guatiao "github.com/Boriken-Dev/guatiao/bindings/go/guatiao"
	greeterkind "github.com/Boriken-Dev/guatiao/examples/greeter_kind/go"
)

// A Rhai script tells a listener served in Go. On Windows Go's runtime
// aborts a callback entered on a thread that reserves more than 64 MiB of
// stack, which a Rhai engine's thread can: the slot then answers
// Unsupported (`heard` has no words to carry) and the process lives.
// Everywhere else, and on a thread that fits, the listener hears the
// greeting.
func TestAListenerServedInGoIsToldByAScriptOnItsEnginesThread(t *testing.T) {
	source := os.Getenv("GUATIAO_RHAI_SOURCE")
	if source == "" {
		source = filepath.Join(repo, "crates", "guatiao-source-rhai", "target", "debug", libName("guatiao_source_rhai"))
	}
	if _, err := os.Stat(source); err != nil {
		t.Skip("the Rhai source is not built (GUATIAO_RHAI_SOURCE or crates/guatiao-source-rhai/target/debug): " + source)
	}
	rhai, err := guatiao.NewRegistry("go-rhai-listener", "0.1")
	if err != nil {
		t.Fatal(err)
	}
	defer rhai.Close()
	config := map[string]any{
		"dirs":  []string{filepath.Join(repo, "examples", "rhai_provider")},
		"kinds": []string{filepath.Join(repo, "examples", "greeter_kind", "include", "greeter_kind.kinds.json")},
	}
	if err := rhai.AddSourceFile(source, config); err != nil {
		t.Fatal(err)
	}
	if _, err := rhai.Refresh(); err != nil {
		t.Fatal(err)
	}
	g, err := greeterkind.GreeterKind.Bind(rhai, "rhai_greeter_hello")
	if err != nil {
		t.Fatal(err)
	}
	e := &tape{}
	err = g.GreetInto("ana", e)
	if err != nil {
		if runtime.GOOS != "windows" || !errors.Is(err, guatiao.ErrUnsupported) {
			t.Fatal(err)
		}
		if len(e.heard) != 0 {
			t.Fatalf("a refused slot ran: %v", e.heard)
		}
		return
	}
	if !reflect.DeepEqual(e.heard, []string{"hello, ana"}) || e.closed != 0 {
		t.Fatalf("%v %d", e.heard, e.closed)
	}
}
