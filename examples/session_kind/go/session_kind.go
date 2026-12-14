// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Package sessionkind declares an object kind whose slots are named close
// and closed: a remote ends an object with Destroy and asks Destroyed, so
// both names stay the kind's own.
package sessionkind

//go:generate go run github.com/Boriken-Dev/guatiao/bindings/go/guatiao/cmd/guatiao-kind -document ../include/session_kind.kinds.json

// A conversation with a service.
//
//guatiao:kind session
type Session interface {
	// The session's identifier.
	SessionId() (string, error)
	// Ends the conversation, saying why.
	Close(reason string) (bool, error)
	// Whether the conversation has ended.
	//
	//guatiao:infallible
	Closed() (bool, error)
	Destroy() error
}

// Starts sessions.
//
//guatiao:kind opener
type Opener interface {
	// A session under `name`.
	Open(name string) (Session, error)
}
