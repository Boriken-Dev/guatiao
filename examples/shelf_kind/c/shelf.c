/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * A LIBRARY, written in C when the shelf kind was born, and never edited
 * since: built against the header of either generation, it is the same
 * shelf. Against the newer header its table is larger, and the word and
 * slot it does not name are zero: generation 1 not offered, which a host
 * of either generation takes.
 *
 * Its tables are written with designated initialisers, which is what
 * keeps a word a later header adds from shifting a slot; and it checks a
 * basket's table reaches the slot it calls, never that it is as large as
 * this header's, which a basket built before a later generation is not.
 */

#include <stddef.h>
#include <string.h>

#include "shelf_kind.h"

#if defined(_WIN32)
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
#endif

static const char *const ITEMS[] = {"apple", "pear", "fig"};
#define ITEM_COUNT (sizeof(ITEMS) / sizeof(ITEMS[0]))

static guatiao_status refuse(guatiao_provider_error *err, guatiao_status status,
                             const char *why) {
  err->status = status;
  err->message.ptr = (uint8_t *)why;
  err->message.len = strlen(why);
  err->message.cap = 0;
  err->message.alloc = NULL;
  return status;
}

static guatiao_status count(void *ctx, uint64_t *out) {
  (void)ctx;
  *out = ITEM_COUNT;
  return GUATIAO_OK;
}

/* Two of each item, one at a time; the basket is this file's from the
 * call on, and destroyed here whatever happens. */
static guatiao_status pack(void *ctx, guatiao_object basket, uint64_t *out,
                           guatiao_provider_error *err) {
  (void)ctx;
  const basket_vtable *t = (const basket_vtable *)basket.table;
  if (!t || basket.size < offsetof(basket_vtable, put) + sizeof t->put ||
      t->header.floor_hash != basket_vtable_FLOOR_HASH || !t->destroy || !t->put) {
    return refuse(err, GUATIAO_ERR_WRONG_KIND, "not a basket");
  }
  guatiao_status st = GUATIAO_OK;
  uint64_t put = 0;
  for (size_t i = 0; i < ITEM_COUNT && st == GUATIAO_OK; i++) {
    for (int twice = 0; twice < 2 && st == GUATIAO_OK; twice++) {
      st = t->put(basket.ctx, guatiao_cstr(ITEMS[i]), err);
      put += st == GUATIAO_OK;
    }
  }
  t->destroy(basket.ctx);
  *out = put;
  return st;
}

static const shelf_vtable SHELF = {
    .header = {(uint32_t)sizeof(shelf_vtable), shelf_vtable_FLOOR_HASH},
    .count = count,
    .pack = pack,
};

/* ---- the envelope ------------------------------------------------------ */

static const guatiao_str KINDS[] = {{(const uint8_t *)"shelf", 5}};

static const guatiao_kind_table TABLES[] = {{
    (uint32_t)sizeof(guatiao_kind_table),
    (uint32_t)sizeof(shelf_vtable),
    {(const uint8_t *)"shelf", 5},
    &SHELF,
}};

static guatiao_provider_info PROVIDER;
static guatiao_library_info LIBRARY;

EXPORT const char guatiao_declares[] = "kind=shelf\0";

EXPORT const guatiao_library_info *guatiao_library_entry(const guatiao_host_info *host) {
  if (!host || host->abi_version != GUATIAO_ABI_VERSION) {
    return NULL;
  }
  memset(&PROVIDER, 0, sizeof(PROVIDER));
  PROVIDER.struct_size = (uint32_t)sizeof(guatiao_provider_info);
  PROVIDER.kinds.ptr = KINDS;
  PROVIDER.kinds.len = 1;
  PROVIDER.id = guatiao_cstr("c_shelf");
  PROVIDER.display_name = guatiao_cstr("A shelf, in C");
  PROVIDER.version = guatiao_cstr("1.0");
  PROVIDER.tables.ptr = TABLES;
  PROVIDER.tables.len = 1;
  PROVIDER.tables.stride = sizeof(guatiao_kind_table);

  memset(&LIBRARY, 0, sizeof(LIBRARY));
  LIBRARY.struct_size = (uint32_t)sizeof(guatiao_library_info);
  LIBRARY.abi_version = GUATIAO_ABI_VERSION;
  LIBRARY.id = guatiao_cstr("shelf_c");
  LIBRARY.version = guatiao_cstr("1.0");
  LIBRARY.providers.ptr = &PROVIDER;
  LIBRARY.providers.len = 1;
  LIBRARY.providers.stride = sizeof(guatiao_provider_info);
  return &LIBRARY;
}
