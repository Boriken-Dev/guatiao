// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

package testvault

import "github.com/Boriken-Dev/guatiao/bindings/go/guatiao"

//go:generate go run ../../cmd/guatiao-kind -document vault.kinds.json

//guatiao:kind vault
type Vault interface {
	//guatiao:sensitive
	Read(key string) (*guatiao.Value, error)
	//guatiao:sensitive map
	Every() (*guatiao.Value, error)
	//guatiao:sensitive list
	History() (*guatiao.Value, error)
	//guatiao:infallible
	//guatiao:sensitive text
	Pin() (*guatiao.Value, error)
	//guatiao:sensitive
	Count() (uint32, error)
	Label() (string, error)
}
