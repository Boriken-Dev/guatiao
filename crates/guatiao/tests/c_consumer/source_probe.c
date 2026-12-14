/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * A source that serves nothing and leaves two marks, for the tests of a
 * source's declared settings.
 *
 * When the loader runs its initialiser it appends a line to the file
 * MARKER_FILE names, and when its entry point runs it appends another: a
 * test reads the file to tell whether, and how far, the code ran.
 *
 * SETTINGS_HEADER, when given, names a header that defines SETTINGS_TEXT,
 * the settings declaration exported under `guatiao_source_settings`; with
 * none, the file declares no settings. NOT_A_SOURCE leaves out the
 * `source=` declaration.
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
#error "MARKER_FILE names the file the marks are appended to"
#endif

static void mark(const char *what) {
  FILE *f = fopen(MARKER_FILE, "a");
  if (f) {
    fputs(what, f);
    fputs("\n", f);
    fclose(f);
  }
}

__attribute__((constructor)) static void mapped(void) { mark("mapped"); }

#if !defined(NOT_A_SOURCE)
EXPORT const char guatiao_declares[] = "source=probe\0";
#endif

#if defined(SETTINGS_HEADER)
#include SETTINGS_HEADER
EXPORT const char guatiao_source_settings[] = SETTINGS_TEXT;
#endif

static guatiao_status probe_list(void *ctx, const guatiao_host_info *host, guatiao_list *out,
                                 guatiao_provider_error *err) {
  (void)ctx;
  (void)host;
  (void)err;
  out->ptr = NULL;
  out->len = 0;
  out->cap = 0;
  out->alloc = NULL;
  return GUATIAO_OK;
}

static guatiao_status probe_open(void *ctx, const guatiao_host_info *host, guatiao_str id,
                                 const guatiao_library_info **out, guatiao_provider_error *err) {
  (void)ctx;
  (void)host;
  (void)id;
  (void)out;
  (void)err;
  return GUATIAO_ERR_NOT_FOUND;
}

static guatiao_source_info SOURCE;

EXPORT guatiao_status guatiao_source(const guatiao_host_info *host, const guatiao_value *config,
                                     const guatiao_source_info **out,
                                     guatiao_provider_error *err) {
  (void)config;
  (void)err;
  if (!host || host->abi_version != GUATIAO_ABI_VERSION) {
    return GUATIAO_ERR_UNSUPPORTED;
  }
  mark("entered");
  memset(&SOURCE, 0, sizeof(SOURCE));
  SOURCE.struct_size = (uint32_t)sizeof(guatiao_source_info);
  SOURCE.abi_version = GUATIAO_ABI_VERSION;
  SOURCE.list = probe_list;
  SOURCE.open = probe_open;
  *out = &SOURCE;
  return GUATIAO_OK;
}
