/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * A library and a source in one file that imports `import_dep`, so it
 * maps only where the loader finds that library. Its entry point declines
 * every host and its source refuses every configuration: the answer a
 * host gets back says the file mapped, and nothing else is needed.
 *
 * With IMPORT_PLUGIN_DELAY (Windows) `import_dep` is delay-loaded, and with
 * IMPORT_PLUGIN_OWN_DIR as well the plugin adds its own directory to the
 * search before the first call. With IMPORT_PLUGIN_TWO it imports
 * `import_dep2` as well. With
 * IMPORT_PLUGIN_LIBRARY its entry point answers a library with one
 * provider (a library listing none is refused) whose `unload` slot agrees,
 * so a host can unload it.
 *
 * When the variable GUATIAO_IMPORT_MARKER names a file, its initialiser
 * appends `import_plugin` and a newline to it, as `import_dep.c`'s does.
 */

#define _CRT_SECURE_NO_WARNINGS
#include <stdio.h>
#include <stdlib.h>

#include "guatiao.h"

__attribute__((constructor)) static void mark(void) {
  const char *marker = getenv("GUATIAO_IMPORT_MARKER");
  FILE *f = marker ? fopen(marker, "a") : NULL;
  if (f) {
    fputs("import_plugin\n", f);
    fclose(f);
  }
}

#if defined(_WIN32)
#define EXPORT __declspec(dllexport)
#define IMPORT __declspec(dllimport)
#else
#define EXPORT __attribute__((visibility("default")))
#define IMPORT
#endif

IMPORT int import_dep_mark(void);
#if defined(IMPORT_PLUGIN_TWO)
IMPORT int import_dep_second_mark(void);
#endif

#if defined(IMPORT_PLUGIN_DELAY)
#include <string.h>
#include <windows.h>
#include <delayimp.h>

/* `import_dep` is delay-loaded: the loader's helper asks for it by name at
 * the first call and raises an exception when it finds none. Asking the
 * same way first turns that into a failure the plugin names in the marker
 * file. */
static int call_dep(void) {
#if defined(IMPORT_PLUGIN_OWN_DIR)
  char path[MAX_PATH];
  HMODULE self;
  if (GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                             GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                         (LPCSTR)&call_dep, &self) &&
      GetModuleFileNameA(self, path, MAX_PATH) > 0) {
    char *dir = strncmp(path, "\\\\?\\", 4) == 0 ? path + 4 : path;
    char *slash = strrchr(dir, '\\');
    if (slash) {
      *slash = 0;
      SetDllDirectoryA(dir);
    }
  }
#endif
  if (!LoadLibraryA("import_dep.dll")) {
    const char *marker = getenv("GUATIAO_IMPORT_MARKER");
    FILE *f = marker ? fopen(marker, "a") : NULL;
    if (f) {
      fputs("import_plugin_delay_failed\n", f);
      fclose(f);
    }
    return -1;
  }
  return import_dep_mark();
}
#else
#define call_dep() import_dep_mark()
#endif

#if defined(IMPORT_PLUGIN_LIBRARY)
#include <string.h>

static guatiao_status agree(void) { return GUATIAO_OK; }

static guatiao_provider_info PROVIDER;
static guatiao_library_info LIBRARY;
#endif

EXPORT const guatiao_library_info *guatiao_library_entry(const guatiao_host_info *host) {
  (void)host;
  (void)call_dep();
#if defined(IMPORT_PLUGIN_TWO)
  (void)import_dep_second_mark();
#endif
#if defined(IMPORT_PLUGIN_LIBRARY)
  memset(&LIBRARY, 0, sizeof(LIBRARY));
  LIBRARY.struct_size = (uint32_t)sizeof(guatiao_library_info);
  LIBRARY.abi_version = GUATIAO_ABI_VERSION;
  LIBRARY.id = guatiao_cstr("import_plugin");
  LIBRARY.version = guatiao_cstr("1.0");
  memset(&PROVIDER, 0, sizeof(PROVIDER));
  PROVIDER.struct_size = (uint32_t)sizeof(guatiao_provider_info);
  PROVIDER.id = guatiao_cstr("import_plugin_provider");
  PROVIDER.display_name = guatiao_cstr("Import plugin");
  LIBRARY.providers.ptr = &PROVIDER;
  LIBRARY.providers.len = 1;
  LIBRARY.providers.stride = sizeof(guatiao_provider_info);
  LIBRARY.unload = agree;
  return &LIBRARY;
#else
  return NULL;
#endif
}

/* A host refuses a source file that declares no settings. */
EXPORT const char guatiao_source_settings[] = "{\"type\":\"object\"}";

EXPORT guatiao_status guatiao_source(const guatiao_host_info *host, const guatiao_value *config,
                                     const guatiao_source_info **out,
                                     guatiao_provider_error *err) {
  (void)host;
  (void)config;
  (void)out;
  (void)err;
  return call_dep() == 7 ? GUATIAO_ERR_UNSUPPORTED : GUATIAO_ERR_INTERNAL;
}
