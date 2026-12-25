// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Package shelfcaller drives shelf_caller, a Rust caller of any shelf built
// against the shelf kind after it grew (shelf_caller_run) and as it was
// born (shelf_caller_run_born): given a registry's host block and a
// provider's key, it calls the shelf through the kind's Rust proxy, hands
// it a Rust basket, and answers what it found. The examples' tests use it
// to have Rust read a shelf written in Go.
package shelfcaller

/*
#cgo CFLAGS: -I${SRCDIR}/../../../crates/guatiao/include
#cgo linux LDFLAGS: -ldl
#include <stdint.h>
#include <stdlib.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <dlfcn.h>
#endif
#include "guatiao.h"

typedef guatiao_status (*sc_run)(const guatiao_host_info *host, guatiao_str key, guatiao_value *out);

static void *sc_open(const char *path, const char *symbol) {
#ifdef _WIN32
  HMODULE h = LoadLibraryA(path);
  return h ? (void *)GetProcAddress(h, symbol) : NULL;
#else
  void *h = dlopen(path, RTLD_NOW | RTLD_LOCAL);
  return h ? dlsym(h, symbol) : NULL;
#endif
}

static uint32_t sc_call(void *fn, const void *host, const char *key, size_t keylen, void *out) {
  guatiao_str k = {(const uint8_t *)key, keylen};
  return ((sc_run)fn)((const guatiao_host_info *)host, k, (guatiao_value *)out);
}

static void *sc_out(void) { return calloc(1, sizeof(guatiao_value)); }
*/
import "C"

import (
	"fmt"
	"unsafe"

	guatiao "github.com/Boriken-Dev/guatiao/bindings/go/guatiao"
)

// Caller is shelf_caller_run and shelf_caller_run_born, loaded from a
// build of shelf_caller.
type Caller struct{ run, born unsafe.Pointer }

// Open loads shelf_caller from path.
func Open(path string) (*Caller, error) {
	cpath := C.CString(path)
	defer C.free(unsafe.Pointer(cpath))
	run, born := C.CString("shelf_caller_run"), C.CString("shelf_caller_run_born")
	defer C.free(unsafe.Pointer(run))
	defer C.free(unsafe.Pointer(born))
	c := &Caller{run: C.sc_open(cpath, run), born: C.sc_open(cpath, born)}
	if c.run == nil || c.born == nil {
		return nil, fmt.Errorf("%s does not open or exports no shelf_caller_run and shelf_caller_run_born", path)
	}
	return c, nil
}

// Run reads the shelf filed under key through host's services as a Rust
// host built after the kind grew, or as one built before it when born, and
// answers the report, a Value to close.
func (c *Caller) Run(host unsafe.Pointer, key string, born bool) (*guatiao.Value, error) {
	fn, name := c.run, "shelf_caller_run"
	if born {
		fn, name = c.born, "shelf_caller_run_born"
	}
	out := C.sc_out()
	ckey := C.CString(key)
	defer C.free(unsafe.Pointer(ckey))
	st := C.sc_call(fn, host, ckey, C.size_t(len(key)), out)
	report := guatiao.ValueFromRaw(out)
	if st != 0 {
		report.Close()
		return nil, fmt.Errorf("%s answered status %d", name, st)
	}
	return report, nil
}
