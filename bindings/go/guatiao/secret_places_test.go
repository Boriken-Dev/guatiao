// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Where a value's secrets stand: the shared vectors every language runs, and
// what the answer shows.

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

type secretPlaceCase struct {
	Name        string
	Schema      any
	Value       any
	Placeholder string
	Places      []guatiao.SecretPlace
	Redacted    any
}

func secretPlaceCases(t *testing.T) []secretPlaceCase {
	t.Helper()
	repo := testenv.Repo()
	if repo == "" {
		t.Skip("the shared vectors live in the repository")
	}
	text, err := os.ReadFile(filepath.Join(repo, "crates", "guatiao", "tests", "vectors", "secret_places.json"))
	if err != nil {
		t.Fatal(err)
	}
	var file struct{ Cases []secretPlaceCase }
	if err := json.Unmarshal(text, &file); err != nil {
		t.Fatal(err)
	}
	if len(file.Cases) == 0 {
		t.Fatal("the vector file holds no case")
	}
	return file.Cases
}

func TestEverySecretPlacesVector(t *testing.T) {
	cases := secretPlaceCases(t)
	for _, c := range cases {
		t.Run(c.Name, func(t *testing.T) {
			found, err := guatiao.SecretPlaces(c.Schema, c.Value)
			if err != nil {
				t.Fatal(err)
			}
			if want := c.Places; !reflect.DeepEqual(found, want) {
				t.Errorf("places %v, want %v", found, want)
			}
			hidden, err := guatiao.Redact(c.Schema, c.Value, c.Placeholder)
			if err != nil {
				t.Fatal(err)
			}
			defer hidden.Close()
			got, err := hidden.Any()
			if err != nil {
				t.Fatal(err)
			}
			if want := plainOf(t, c.Redacted); !reflect.DeepEqual(got, want) {
				t.Errorf("redacted %#v, want %#v", got, want)
			}
			// No value is in the answer; every secret of the file starts so.
			if shown := fmt.Sprintf("%v %+v %#v", found, found, found); strings.Contains(shown, "s3cret") {
				t.Errorf("a secret is shown: %s", shown)
			}
		})
	}
	t.Logf("%d cases ran", len(cases))
}

func TestSecretPlacesIsAPathAndAFlag(t *testing.T) {
	schema := map[string]any{
		"type": "object",
		"properties": map[string]any{
			"password": map[string]any{"type": "string", "x-sensitive": true},
		},
	}
	found, err := guatiao.SecretPlaces(schema, map[string]any{"password": "s3cret-1", "zextra": 1})
	if err != nil {
		t.Fatal(err)
	}
	want := []guatiao.SecretPlace{{Key: "password", Declared: true}, {Key: "zextra", Declared: false}}
	if !reflect.DeepEqual(found, want) {
		t.Errorf("got %v, want %v", found, want)
	}
}

func TestSecretPlacesRefusesASchemaThatIsNoMap(t *testing.T) {
	if _, err := guatiao.SecretPlaces(5, map[string]any{}); !errors.Is(err, guatiao.ErrWrongKind) {
		t.Fatalf("got %v, want ErrWrongKind", err)
	}
}
