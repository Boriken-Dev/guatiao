// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package guatiao_test

// The check on another thread: a script source reads its library's files
// on its engine's own thread, and a check calling its registry is busy.

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"testing"

	guatiao "github.com/Boriken-Dev/guatiao/bindings/go/guatiao"
	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao/internal/testenv"
)

func rhaiSource(t *testing.T) string {
	t.Helper()
	path := os.Getenv("GUATIAO_RHAI_SOURCE")
	if path == "" {
		path = filepath.Join(testenv.Repo(), "crates", "guatiao-source-rhai", "target", "debug", testenv.Filename("guatiao_source_rhai"))
	}
	if _, err := os.Stat(path); err != nil {
		t.Skip("the Rhai source is not built (GUATIAO_RHAI_SOURCE or crates/guatiao-source-rhai/target/debug): " + path)
	}
	return path
}

// The check is called off the host's thread and obeyed both ways, where Go's
// runtime accepts a callback on that thread.
func TestACheckIsCalledOnTheEnginesOwnThreadAndItsAnswerHolds(t *testing.T) {
	source := rhaiSource(t)
	repo := testenv.Repo()
	config := map[string]any{
		"dirs":  []string{filepath.Join(repo, "examples", "rhai_provider")},
		"kinds": []string{filepath.Join(repo, "examples", "greeter_kind", "include", "greeter_kind.kinds.json")},
	}
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	host := testenv.ThreadID()
	// A mapped library cannot be deleted on Windows, so its copy is left to
	// the temporary directory rather than the test's cleanup.
	copies := filepath.Join(t.TempDir(), "copies")
	if runtime.GOOS == "windows" {
		dir, err := os.MkdirTemp("", "guatiao-go-rhai-copies-")
		if err != nil {
			t.Fatal(err)
		}
		copies = dir
	}
	for _, refuse := range []bool{false, true} {
		type look struct {
			role   guatiao.Role
			name   string
			thread uint64
		}
		var mu sync.Mutex
		var seen []look
		reg, err := guatiao.NewRegistry("go-rhai-verified", "0.1")
		if err != nil {
			t.Fatal(err)
		}
		err = reg.SetVerify(&guatiao.Verify{
			Placement: guatiao.PlacementCopy,
			Dir:       copies,
			Check: func(c guatiao.Checked) error {
				name := filepath.Base(c.Path)
				mu.Lock()
				seen = append(seen, look{c.Role, name, testenv.ThreadID()})
				mu.Unlock()
				if refuse && name == "rhai_greeter.rhai" {
					return errors.New("rhai_greeter.rhai is not pinned")
				}
				return nil
			},
		})
		if err != nil {
			t.Fatal(err)
		}
		if err := reg.AddSourceFile(source, config); err != nil {
			// Go's runtime aborts a callback entered on a thread reserving
			// more than 64 MiB of stack, which the engine's thread can on
			// Windows: the check is then refused with its reason.
			if runtime.GOOS == "windows" && strings.Contains(err.Error(), "64 MiB of stack") {
				reg.Close()
				t.Skip("the engine's thread reserves too much stack for a Go callback: " + err.Error())
			}
			t.Fatal(err)
		}
		changed, err := reg.Refresh()
		if err != nil {
			t.Fatal(err)
		}
		mu.Lock()
		off := false
		script := 0
		for _, s := range seen {
			if s.name == "rhai_greeter.rhai" {
				script++
				if s.role != guatiao.RoleFile {
					t.Errorf("the script was shown as role %v", s.role)
				}
				off = off || s.thread != host
			}
		}
		mu.Unlock()
		if script == 0 || !off {
			t.Fatalf("refuse=%v: the script was shown %d times, off the host's thread: %v", refuse, script, off)
		}
		if refuse {
			if loaded, _ := changed["loaded"].([]any); len(loaded) != 0 {
				t.Fatalf("a refused script loaded: %v", changed)
			}
			if !strings.Contains(fmt.Sprint(changed["refused"]), "rhai_greeter.rhai is not pinned") {
				t.Fatalf("%v", changed)
			}
		} else if !strings.Contains(fmt.Sprint(changed["loaded"]), "rhai_greeter") {
			t.Fatalf("%v", changed)
		}
		reg.Close()
	}
}

func TestACheckCallingItsOwnRegistryIsAnsweredBusy(t *testing.T) {
	file, err := testenv.BuildC("greeter_in_c.c", mappedDir(t), "go_verify_busy")
	if err != nil {
		t.Skip("the greeter written in C is not built: " + err.Error())
	}
	reg := registry(t)
	var inner error
	err = reg.SetVerify(&guatiao.Verify{Check: func(guatiao.Checked) error {
		_, inner = reg.Libraries()
		return nil
	}})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := reg.LoadFile(file); err != nil {
		t.Fatal(err)
	}
	if !errors.Is(inner, guatiao.ErrBusy) {
		t.Fatalf("a call from inside the check answered %v", inner)
	}
}
