/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * A HOST, written in C, of the shelf kind: one source, built against the
 * header of either generation. Against the newer one (SHELF_GENERATION_1
 * defined) it asks whether the shelf offers `capacity` before calling it,
 * and hands over a basket offering `put_many`; against the older one it
 * knows neither.
 *
 * Usage: host <library file> <provider key>
 *
 * It prints what it found, a line each, for its test to compare:
 *
 *   generations <n>        (newer header only)
 *   count <n>
 *   packed <n>: <what the basket was told, in order>
 *   capacity <n> | capacity absent   (newer header only)
 */

#include <stddef.h>
#include <stdio.h>
#include <string.h>

#include "shelf_kind.h"

static int failures = 0;

#define CHECK(cond, ...)                          \
  do {                                            \
    if (!(cond)) {                                \
      printf("FAIL %s:%d: ", __FILE__, __LINE__); \
      printf(__VA_ARGS__);                        \
      printf("\n");                               \
      failures++;                                 \
    }                                             \
  } while (0)

/* Whether `size` bytes of a table reach the slot at `offset`. */
#define REACHES(size, type, slot) ((size) >= offsetof(type, slot) + sizeof(void *))

/* ---- the basket this host hands over ----------------------------------- */

typedef struct basket {
  char told[256];
  int destroyed;
} basket;

static void tell(basket *b, const char *what, size_t len) {
  size_t at = strlen(b->told);
  if (at + len + 2 >= sizeof(b->told)) {
    return;
  }
  if (at) {
    b->told[at++] = ' ';
  }
  memcpy(b->told + at, what, len);
  b->told[at + len] = '\0';
}

static void basket_destroy(void *ctx) { ((basket *)ctx)->destroyed++; }

static guatiao_status basket_put(void *ctx, guatiao_str item, guatiao_provider_error *err) {
  (void)err;
  tell((basket *)ctx, (const char *)item.ptr, item.len);
  return GUATIAO_OK;
}

#ifdef BASKET_GENERATION_1
static guatiao_status basket_put_many(void *ctx, guatiao_str item, uint64_t times,
                                      guatiao_provider_error *err) {
  (void)err;
  char said[64];
  int n = snprintf(said, sizeof(said), "%.*s*%llu", (int)item.len, (const char *)item.ptr,
                   (unsigned long long)times);
  tell((basket *)ctx, said, n > 0 ? (size_t)n : 0);
  return GUATIAO_OK;
}
#endif

static const basket_vtable BASKET = {
    .header = {(uint32_t)sizeof(basket_vtable), basket_vtable_FLOOR_HASH},
    .destroy = basket_destroy,
    .put = basket_put,
#ifdef BASKET_GENERATION_1
    .basket_generation_1 = BASKET_GENERATION_1,
    .put_many = basket_put_many,
#endif
};

/* ---- the shelf it reads ------------------------------------------------ */

static guatiao_str s(const char *lit) { return guatiao_cstr(lit); }

int main(int argc, char **argv) {
  guatiao_alloc alloc = GUATIAO_ALLOC_MALLOC;
  guatiao_value answer = {0};
  guatiao_status st;

  if (argc < 3) {
    printf("FAIL: usage: %s <library> <provider key>\n", argv[0]);
    return 2;
  }
  guatiao_registry *reg = guatiao_registry_new(s("shelf-host"), s("1.0"), &alloc);
  CHECK(reg != NULL, "a registry could not be created");
  if (!reg) {
    return 1;
  }
  st = guatiao_registry_load_file(reg, s(argv[1]), &alloc, &answer);
  CHECK(st == GUATIAO_OK && guatiao_map_find(&answer, s("loaded")) != NULL,
        "the library did not load: %d", (int)st);
  guatiao_value_free(&answer);

  size_t size = 0;
  guatiao_str provider = s(argv[2]);
  const shelf_vtable *shelf =
      (const shelf_vtable *)guatiao_registry_provider_table(reg, provider, s("shelf"), &size);
  CHECK(shelf != NULL, "no shelf table");
  if (!shelf) {
    guatiao_registry_free(reg);
    return 1;
  }
  /* The slots this host calls, and no more: a table built before a later
   * generation is smaller than this header's. */
  if (shelf->header.struct_size < size) {
    size = shelf->header.struct_size;
  }
  CHECK(REACHES(size, shelf_vtable, pack), "a table smaller than the kind's: %zu", size);
  CHECK(shelf->header.floor_hash == shelf_vtable_FLOOR_HASH, "another declaration");
  void *ctx = guatiao_registry_provider_ctx(reg, provider);

#ifdef SHELF_GENERATION_1
  /* Generation 1 is offered when the table reaches its word and the word
   * holds its hash; 0 with its slots null is not offered; anything else
   * was built from another declaration. */
  int generations = 1;
  if (REACHES(size, shelf_vtable, shelf_generation_1)) {
    if (shelf->shelf_generation_1 == SHELF_GENERATION_1) {
      generations = 2;
    } else {
      CHECK(shelf->shelf_generation_1 == 0 && !shelf->capacity,
            "generation 1 was built from another declaration");
    }
  }
  printf("generations %d\n", generations);
#endif

  uint64_t n = 0;
  CHECK(shelf->count(ctx, &n) == GUATIAO_OK, "count refused");
  printf("count %llu\n", (unsigned long long)n);

  basket b;
  memset(&b, 0, sizeof(b));
  guatiao_object handed = {&BASKET, sizeof(basket_vtable), &b};
  guatiao_provider_error err;
  memset(&err, 0, sizeof(err));
  st = shelf->pack(ctx, handed, &n, &err);
  CHECK(st == GUATIAO_OK, "pack refused: %d", (int)st);
  CHECK(b.destroyed == 1, "the basket was destroyed %d times", b.destroyed);
  printf("packed %llu: %s\n", (unsigned long long)n, b.told);

#ifdef SHELF_GENERATION_1
  if (generations > 1 && REACHES(size, shelf_vtable, capacity) && shelf->capacity) {
    CHECK(shelf->capacity(ctx, &n) == GUATIAO_OK, "capacity refused");
    printf("capacity %llu\n", (unsigned long long)n);
  } else {
    printf("capacity absent\n");
  }
#endif

  guatiao_registry_free(reg);
  if (failures) {
    printf("%d check(s) failed\n", failures);
    return 1;
  }
  return 0;
}
