/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * A library whose initialiser leaves a mark: when the loader runs it, it
 * appends its id and a newline to the file MARKER_FILE names. A test reads
 * that file to tell whether, and which, code of a file ran.
 *
 * MARKER_FILE (required) is the marker's path as a C string, MARKER_ID
 * the library's id (default "ctor_marker"), and MARKER_FLAVOUR, when
 * given, is declared as `flavour=<it>` beside `kind=marker`. Its one
 * provider has no table: a library listing none is refused. With
 * MARKER_DECLINES defined, its entry point answers null: a library with
 * nothing for this host.
 */

#define _CRT_SECURE_NO_WARNINGS
#include <stdio.h>
#include <string.h>

#include "guatiao.h"

#if defined(_WIN32)
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
#endif

#ifndef MARKER_FILE
#error "MARKER_FILE names the file the initialiser appends to"
#endif
#ifndef MARKER_ID
#define MARKER_ID "ctor_marker"
#endif

#if defined(_MSC_VER) && !defined(__clang__)
static void mark(void);
/* The CRT runs every pointer in .CRT$XCU at startup; /include (which needs a
 * non-static symbol) keeps the linker from dropping it; x86 prefixes names with _. */
#pragma section(".CRT$XCU", read)
__declspec(allocate(".CRT$XCU")) void (*const mark_init)(void) = mark;
#if defined(_M_IX86)
#pragma comment(linker, "/include:_mark_init")
#else
#pragma comment(linker, "/include:mark_init")
#endif
static void mark(void) {
#else
__attribute__((constructor)) static void mark(void) {
#endif
  FILE *f = fopen(MARKER_FILE, "a");
  if (f) {
    fputs(MARKER_ID "\n", f);
    fclose(f);
  }
}

#if defined(MARKER_FLAVOUR)
EXPORT const char guatiao_declares[] = "kind=marker\0flavour=" MARKER_FLAVOUR "\0";
#endif

static guatiao_provider_info PROVIDER;
static guatiao_library_info LIBRARY;

EXPORT const guatiao_library_info *guatiao_library_entry(const guatiao_host_info *host) {
  (void)host;
#if defined(MARKER_DECLINES)
  return NULL;
#endif
  memset(&LIBRARY, 0, sizeof(LIBRARY));
  LIBRARY.struct_size = (uint32_t)sizeof(guatiao_library_info);
  LIBRARY.abi_version = GUATIAO_ABI_VERSION;
  LIBRARY.id = guatiao_cstr(MARKER_ID);
  LIBRARY.version = guatiao_cstr("1.0");
  memset(&PROVIDER, 0, sizeof(PROVIDER));
  PROVIDER.struct_size = (uint32_t)sizeof(guatiao_provider_info);
  PROVIDER.id = guatiao_cstr(MARKER_ID "_provider");
  PROVIDER.display_name = guatiao_cstr("Marker");
  LIBRARY.providers.ptr = &PROVIDER;
  LIBRARY.providers.len = 1;
  LIBRARY.providers.stride = sizeof(guatiao_provider_info);
  return &LIBRARY;
}
