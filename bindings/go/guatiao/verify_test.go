// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package guatiao_test

// Verified loading through the binding's own callback: a check over the
// exact bytes, refusing and accepting, and the race probe.

import (
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	guatiao "github.com/Boriken-Dev/guatiao/bindings/go/guatiao"
	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao/internal/testenv"
)

// markerPair builds the checked library and its replacement, each
// initialiser appending its id to the marker file; the checked one is
// copied to library.
func markerPair(t *testing.T) (library, replacement, marker string) {
	t.Helper()
	dir := mappedDir(t)
	marker = filepath.Join(dir, "marker.txt")
	build := func(id string) string {
		file, err := testenv.BuildCWith("ctor_marker.c", dir, id,
			fmt.Sprintf("MARKER_FILE=%q", filepath.ToSlash(marker)), fmt.Sprintf("MARKER_ID=%q", id))
		if err != nil {
			t.Skip("the marker library written in C is not built: " + err.Error())
		}
		return file
	}
	checked := build("verified_checked")
	replacement = build("verified_swapped")
	library = filepath.Join(dir, "library"+filepath.Ext(checked))
	bytes, err := os.ReadFile(checked)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(library, bytes, 0o755); err != nil {
		t.Fatal(err)
	}
	return
}

func ran(marker string) []string {
	text, err := os.ReadFile(marker)
	if err != nil {
		return nil
	}
	return strings.Fields(string(text))
}

func digestOf(path string) string {
	bytes, _ := os.ReadFile(path)
	sum := sha256.Sum256(bytes)
	return "sha256:" + hex.EncodeToString(sum[:])
}

func TestARefusingCheckOverTheCGreeterLoadsNothing(t *testing.T) {
	file, err := testenv.BuildC("greeter_in_c.c", mappedDir(t), "go_verify_greeter")
	if err != nil {
		t.Skip("the greeter written in C is not built: " + err.Error())
	}
	reg := registry(t)
	var seen []guatiao.Checked
	err = reg.SetVerify(&guatiao.Verify{Check: func(c guatiao.Checked) error {
		seen = append(seen, c)
		return errors.New("go_verify_greeter is not pinned")
	}})
	if err != nil {
		t.Fatal(err)
	}
	report, err := reg.LoadFile(file)
	if err != nil {
		t.Fatal(err)
	}
	if failed, _ := report["failed"].(string); !strings.Contains(failed, "is not pinned") {
		t.Fatalf("%v", report)
	}
	if report["digest"] != digestOf(file) {
		t.Fatalf("digest %v, want %v", report["digest"], digestOf(file))
	}
	libs, _ := reg.Libraries()
	if len(libs) != 0 {
		t.Fatalf("a refused library is loaded: %v", libs)
	}
	if len(seen) != 1 || seen[0].Role != guatiao.RoleLibrary {
		t.Fatalf("the check was shown %v", seen)
	}
	bytes, _ := os.ReadFile(file)
	sum := sha256.Sum256(bytes)
	if string(seen[0].Data) != string(bytes) || seen[0].SHA256 != sum || seen[0].Digest() != digestOf(file) {
		t.Fatal("the check was shown other bytes than the file's")
	}
}

func TestAnAcceptingCheckOverTheCGreeterLoadsItAndTheReportSaysSo(t *testing.T) {
	file, err := testenv.BuildC("greeter_in_c.c", mappedDir(t), "go_verify_greeter")
	if err != nil {
		t.Skip("the greeter written in C is not built: " + err.Error())
	}
	reg := registry(t)
	if err := reg.SetVerify(&guatiao.Verify{Check: func(guatiao.Checked) error { return nil }}); err != nil {
		t.Fatal(err)
	}
	report, err := reg.LoadFile(file)
	if err != nil {
		t.Fatal(err)
	}
	loaded, _ := report["loaded"].(map[string]any)
	verified, _ := loaded["verified"].(map[string]any)
	if verified["digest"] != digestOf(file) {
		t.Fatalf("%v", report)
	}
	if allowances, _ := verified["allowances"].([]any); len(allowances) != 0 {
		t.Fatalf("a load with every check on used an allowance: %v", allowances)
	}
	providers, _ := reg.Providers("greeter")
	if len(providers) == 0 {
		t.Fatal("the checked greeter serves nothing")
	}
}

func TestTheRaceProbeTheCheckReplacesTheFileAndTheCheckedBytesMap(t *testing.T) {
	library, replacement, marker := markerPair(t)
	checkedBytes, _ := os.ReadFile(library)
	replacementBytes, _ := os.ReadFile(replacement)
	reg := registry(t)
	var shown [][]byte
	err := reg.SetVerify(&guatiao.Verify{
		Placement: guatiao.PlacementCopy,
		Dir:       filepath.Join(filepath.Dir(marker), "copies"),
		Check: func(c guatiao.Checked) error {
			shown = append(shown, c.Data)
			// A copy is never held, so the swap succeeds on every platform.
			return os.WriteFile(c.Path, replacementBytes, 0o755)
		},
	})
	if err != nil {
		t.Fatal(err)
	}
	report, err := reg.LoadFile(library)
	if err != nil {
		t.Fatal(err)
	}
	loaded, _ := report["loaded"].(map[string]any)
	if loaded["id"] != "verified_checked" {
		t.Fatalf("the replacement mapped: %v", report)
	}
	verified, _ := loaded["verified"].(map[string]any)
	copyPath, _ := verified["copy"].(string)
	if got, _ := os.ReadFile(copyPath); string(got) != string(checkedBytes) {
		t.Fatal("the copy does not hold the bytes checked")
	}
	if len(shown) != 1 || string(shown[0]) != string(checkedBytes) {
		t.Fatal("the check was shown other bytes")
	}
	if now, _ := os.ReadFile(library); string(now) != string(replacementBytes) {
		t.Fatal("the file was not replaced inside the check")
	}
	if got := ran(marker); !slices.Equal(got, []string{"verified_checked"}) {
		t.Fatalf("ran %v", got)
	}
}

func TestTheSameSwapWithoutACheckMapsTheReplacement(t *testing.T) {
	library, replacement, marker := markerPair(t)
	bytes, _ := os.ReadFile(replacement)
	if err := os.WriteFile(library, bytes, 0o755); err != nil {
		t.Fatal(err)
	}
	reg := registry(t)
	report, err := reg.LoadFile(library)
	if err != nil {
		t.Fatal(err)
	}
	loaded, _ := report["loaded"].(map[string]any)
	if loaded["id"] != "verified_swapped" || loaded["verified"] != nil {
		t.Fatalf("%v", report)
	}
	if got := ran(marker); !slices.Equal(got, []string{"verified_swapped"}) {
		t.Fatalf("ran %v", got)
	}
}

func TestARefusedLibraryNeverRunsAndAnAcceptedOneDoes(t *testing.T) {
	library, _, marker := markerPair(t)
	reg := registry(t)
	if err := reg.SetVerify(&guatiao.Verify{Check: func(guatiao.Checked) error {
		return &guatiao.Error{Status: guatiao.BadValue, Message: "bad bytes"}
	}}); err != nil {
		t.Fatal(err)
	}
	report, _ := reg.LoadFile(library)
	if failed, _ := report["failed"].(string); !strings.Contains(failed, "bad bytes") {
		t.Fatalf("%v", report)
	}
	if got := ran(marker); len(got) != 0 {
		t.Fatalf("an initialiser ran: %v", got)
	}
	if err := reg.SetVerify(&guatiao.Verify{Check: func(guatiao.Checked) error { return nil }}); err != nil {
		t.Fatal(err)
	}
	report, _ = reg.LoadFile(library)
	if loaded, _ := report["loaded"].(map[string]any); loaded["id"] != "verified_checked" {
		t.Fatalf("%v", report)
	}
	if got := ran(marker); !slices.Equal(got, []string{"verified_checked"}) {
		t.Fatalf("ran %v", got)
	}
	if err := reg.SetVerify(nil); err != nil {
		t.Fatal(err)
	}
}

func TestASettingTheCoreCannotTakeIsRefusedAndChangesNothing(t *testing.T) {
	reg := registry(t)
	accept := func(guatiao.Checked) error { return nil }
	for name, v := range map[string]*guatiao.Verify{
		"an unknown bit":       {Check: accept, Allow: guatiao.Allowance(64)},
		"a copy with no dir":   {Check: accept, Placement: guatiao.PlacementCopy},
		"an unknown placement": {Check: accept, Placement: guatiao.Placement(2)},
		"no check":             {},
	} {
		if err := reg.SetVerify(v); !errors.Is(err, guatiao.ErrBadValue) {
			t.Errorf("%s: %v", name, err)
		}
	}
	if n := guatiao.VerifyStatesLive(); n != 0 {
		t.Fatalf("%d settings kept their state after being refused", n)
	}
}

func TestReleasingTheRegistryFreesTheCallbackState(t *testing.T) {
	before := guatiao.VerifyStatesLive()
	reg, err := guatiao.NewRegistry("go-verify-release", "0.1")
	if err != nil {
		t.Fatal(err)
	}
	accept := func(guatiao.Checked) error { return nil }
	if err := reg.SetVerify(&guatiao.Verify{Check: accept}); err != nil {
		t.Fatal(err)
	}
	if err := reg.SetVerify(&guatiao.Verify{Check: accept}); err != nil {
		t.Fatal(err)
	}
	if n := guatiao.VerifyStatesLive() - before; n != 1 {
		t.Fatalf("replacing the setting left %d states, want 1", n)
	}
	reg.Close()
	if n := guatiao.VerifyStatesLive() - before; n != 0 {
		t.Fatalf("freeing the registry left %d states, want 0", n)
	}
}
