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

// The check is called off the host's thread and obeyed both ways. Where the
// engine's thread reserves more than 64 MiB of stack on Windows, which Go's
// runtime cannot attach a callback on, the source is refused with that
// reason instead and nothing loads.
func TestACheckIsCalledOnTheEnginesOwnThreadAndItsAnswerHoldsOrIsRefusedForItsStack(t *testing.T) {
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
	// the checkout's scratch folder rather than the test's cleanup.
	copies := filepath.Join(t.TempDir(), "copies")
	if runtime.GOOS == "windows" {
		scratch := filepath.Join(repo, "target", "tmp", "go-tests")
		if err := os.MkdirAll(scratch, 0o755); err != nil {
			t.Fatal(err)
		}
		dir, err := os.MkdirTemp(scratch, "rhai-copies-")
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
			// Windows: the check is then refused with its reason, and
			// nothing loads.
			if runtime.GOOS != "windows" || !strings.Contains(err.Error(), "64 MiB of stack") {
				t.Fatal(err)
			}
			if !errors.Is(err, guatiao.ErrCheckRefused) {
				t.Errorf("the refusal is not CheckRefused: %v", err)
			}
			if libs, lerr := reg.Libraries(); lerr != nil || len(libs) != 0 {
				t.Fatalf("a refused source loaded libraries: %v %v", libs, lerr)
			}
			reg.Close()
			return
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
