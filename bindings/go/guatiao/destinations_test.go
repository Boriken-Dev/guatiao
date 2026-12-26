// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A stored secret does not follow a changed destination: the shared vectors
// every language runs, and what a refusal says.

package guatiao_test

import (
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	guatiao "github.com/Boriken-Dev/guatiao/bindings/go/guatiao"
	"github.com/Boriken-Dev/guatiao/bindings/go/guatiao/internal/testenv"
)

type vectorBound struct {
	Key string  `json:"key"`
	By  *string `json:"by"`
}

type destinationCase struct {
	Name                      string
	Schema, Stored, Submitted any
	Placeholder               string
	Changed                   []vectorBound
	Refused                   []vectorBound
	Value                     any
}

func destinationCases(t *testing.T) []destinationCase {
	t.Helper()
	repo := testenv.Repo()
	if repo == "" {
		t.Skip("the shared vectors live in the repository")
	}
	text, err := os.ReadFile(filepath.Join(repo, "crates", "guatiao", "tests", "vectors", "destinations.json"))
	if err != nil {
		t.Fatal(err)
	}
	var file struct{ Cases []destinationCase }
	if err := json.Unmarshal(text, &file); err != nil {
		t.Fatal(err)
	}
	if len(file.Cases) == 0 {
		t.Fatal("the vector file holds no case")
	}
	return file.Cases
}

func bounds(list []vectorBound) []guatiao.Bound {
	out := make([]guatiao.Bound, len(list))
	for i, b := range list {
		out[i] = guatiao.Bound(b)
	}
	return out
}

// plainOf is v as Any answers it, read back from a Value.
func plainOf(t *testing.T, v any) any {
	t.Helper()
	value, err := guatiao.NewValue(v)
	if err != nil {
		t.Fatal(err)
	}
	defer value.Close()
	got, err := value.Any()
	if err != nil {
		t.Fatal(err)
	}
	return got
}

func TestEveryDestinationVector(t *testing.T) {
	refusals := 0
	for _, c := range destinationCases(t) {
		t.Run(c.Name, func(t *testing.T) {
			changed, err := guatiao.DestinationsChanged(c.Schema, c.Submitted, c.Stored, c.Placeholder)
			if err != nil {
				t.Fatal(err)
			}
			if want := bounds(c.Changed); !reflect.DeepEqual(changed, want) {
				t.Errorf("changed %v, want %v", changed, want)
			}
			back, err := guatiao.Unredact(c.Schema, c.Submitted, c.Stored, c.Placeholder)
			if c.Refused == nil {
				if err != nil {
					t.Fatal(err)
				}
				defer back.Close()
				got, err := back.Any()
				if err != nil {
					t.Fatal(err)
				}
				if want := plainOf(t, c.Value); !reflect.DeepEqual(got, want) {
					t.Errorf("got %#v, want %#v", got, want)
				}
				return
			}
			refusals++
			var refused *guatiao.SecretsRefused
			if !errors.As(err, &refused) || back != nil {
				t.Fatalf("nothing was refused: %v", err)
			}
			if want := bounds(c.Refused); !reflect.DeepEqual(refused.Refused, want) {
				t.Errorf("refused %v, want %v", refused.Refused, want)
			}
			// Every secret of the file starts with s3cret.
			shown := fmt.Sprintf("%v %+v %#v %v", err, refused, refused, changed)
			if strings.Contains(shown, "s3cret") {
				t.Errorf("a secret is shown: %s", shown)
			}
			for _, b := range refused.Refused {
				if !strings.Contains(err.Error(), b.Key) {
					t.Errorf("%q is not named in %q", b.Key, err)
				}
			}
		})
	}
	if refusals == 0 {
		t.Fatal("no vector was refused")
	}
}

func TestARefusalIsABadValueAndNamesEachSecret(t *testing.T) {
	host := "server.host"
	err := error(&guatiao.SecretsRefused{Refused: []guatiao.Bound{{Key: "server.password", By: &host}, {Key: "token"}}})
	if !errors.Is(err, guatiao.ErrBadValue) {
		t.Fatal("not a bad value")
	}
	want := "guatiao: these secrets have to be typed again: 'server.password' ('server.host' changed), 'token' (nothing is stored for it)"
	if err.Error() != want {
		t.Fatalf("%q", err)
	}
}

func TestAnotherFailureIsNoRefusal(t *testing.T) {
	// Nested past the walk's bound, a position the schema does describe.
	var deep, schema any = "x", map[string]any{"type": "string"}
	for range 200 {
		deep = []any{deep}
		schema = map[string]any{"type": "array", "items": schema}
	}
	var refused *guatiao.SecretsRefused
	_, err := guatiao.Unredact(schema, deep, deep, "*")
	if !errors.Is(err, guatiao.ErrBadValue) || errors.As(err, &refused) {
		t.Fatalf("%v", err)
	}
	if _, err := guatiao.DestinationsChanged(5, map[string]any{}, map[string]any{}, "*"); !errors.Is(err, guatiao.ErrWrongKind) {
		t.Fatalf("%v", err)
	}
}
