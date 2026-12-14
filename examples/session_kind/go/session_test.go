// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package sessionkind

import (
	"os"
	"os/exec"
	"path/filepath"
	"testing"

	guatiao "github.com/Boriken-Dev/guatiao/bindings/go/guatiao"
)

func TestTheDocumentAndTheGlueAreCurrent(t *testing.T) {
	out, err := exec.Command("go", "run", "github.com/Boriken-Dev/guatiao/bindings/go/guatiao/cmd/guatiao-kind",
		"-document", "../include/session_kind.kinds.json", "-check").CombinedOutput()
	if err != nil {
		t.Fatalf("%v\n%s", err, out)
	}
}

type talk struct {
	reason    string
	ended     bool
	destroyed *int
}

func (s *talk) SessionId() (string, error) { return "abc-1", nil }
func (s *talk) Close(reason string) (bool, error) {
	was := s.ended
	s.ended, s.reason = true, reason
	return !was, nil
}
func (s *talk) Closed() (bool, error) { return s.ended, nil }
func (s *talk) Destroy() error        { *s.destroyed++; return nil }

type service struct {
	talk      *talk
	destroyed *int
}

func (s *service) Open(name string) (Session, error) {
	s.talk = &talk{destroyed: s.destroyed}
	return s.talk, nil
}

// A slot named close is called as the kind's, and Destroy is what ends the
// object.
func TestASlotNamedCloseIsTheKindsOwnAndDestroyEndsTheObject(t *testing.T) {
	if os.Getenv("GUATIAO_LIBRARY") == "" {
		os.Setenv("GUATIAO_LIBRARY", filepath.Join("..", "..", "..", "target", "debug"))
	}
	reg, err := guatiao.NewRegistry("session-host", "0.1")
	if err != nil {
		t.Fatal(err)
	}
	defer reg.Close()
	destroyed := 0
	svc := &service{destroyed: &destroyed}
	lib, err := guatiao.LibraryOf(
		guatiao.Single("service", svc, OpenerKind),
		guatiao.LibraryID("go_session"),
		guatiao.LibraryVersion("0.1.0"),
	)
	if err != nil {
		t.Fatal(err)
	}
	defer lib.Close()
	if _, err := reg.RegisterLibrary(lib); err != nil {
		t.Fatal(err)
	}
	opener, err := OpenerKind.Bind(reg, "go_session_service")
	if err != nil {
		t.Fatal(err)
	}
	session, err := opener.Open("one")
	if err != nil {
		t.Fatal(err)
	}
	if id, err := session.SessionId(); err != nil || id != "abc-1" {
		t.Fatalf("session id = %q, %v", id, err)
	}
	if first, err := session.Close("done"); err != nil || !first || svc.talk.reason != "done" {
		t.Fatalf("close = %v, %v (%q)", first, err, svc.talk.reason)
	}
	if got, err := session.Closed(); err != nil || !got {
		t.Fatalf("closed = %v, %v", got, err)
	}
	if session.(*SessionRemote).Destroyed() || destroyed != 0 {
		t.Fatalf("Close is the kind's: destroyed %v, %d", session.(*SessionRemote).Destroyed(), destroyed)
	}
	if err := session.Destroy(); err != nil || !session.(*SessionRemote).Destroyed() || destroyed != 1 {
		t.Fatalf("destroy: %v, %v, %d", err, session.(*SessionRemote).Destroyed(), destroyed)
	}
	if err := session.Destroy(); err != nil || destroyed != 1 {
		t.Fatalf("a second destroy: %v, %d", err, destroyed)
	}
}
