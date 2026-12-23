/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * A HOST, written in C, of a kind lending records.
 *
 * Usage: host <library file> <library key> <provider key>
 *
 * It loads the library, splits a text through the splitter's table, and
 * takes the words as spans: `next` writes into a slice of this file's
 * stack. It destroys the object, then gives every span back from another
 * thread, through the table each span names -- the library's code. The
 * library refuses to unload from the first span on; `unload_unchecked`
 * is this host saying nothing it handed out is alive.
 */

#include <stdio.h>
#include <string.h>

#include "record_kind.h"

#if defined(_WIN32)
#include <windows.h>
#else
#include <pthread.h>
#endif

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

static guatiao_str s(const char *lit) { return guatiao_cstr(lit); }

/* Gives back what a span holds, through its owner, and leaves it empty. */
static void drop_span(span *sp) {
  if (sp->owner && sp->owner->size >= sizeof(span_owner) && sp->owner->release) {
    sp->owner->release(sp->data, sp->len);
  }
  sp->data = NULL;
  sp->len = 0;
  sp->owner = NULL;
}

#define HELD 4

/* The spans a thread gives back. */
typedef struct held {
  span spans[HELD];
  size_t len;
} held;

#if defined(_WIN32)
static DWORD WINAPI give_back(LPVOID arg) {
#else
static void *give_back(void *arg) {
#endif
  held *h = (held *)arg;
  for (size_t i = 0; i < h->len; i++) {
    drop_span(&h->spans[i]);
  }
  return 0;
}

static int on_another_thread(held *h) {
#if defined(_WIN32)
  HANDLE t = CreateThread(NULL, 0, give_back, h, 0, NULL);
  if (!t) {
    return 0;
  }
  WaitForSingleObject(t, INFINITE);
  CloseHandle(t);
  return 1;
#else
  pthread_t t;
  if (pthread_create(&t, NULL, give_back, h) != 0) {
    return 0;
  }
  pthread_join(t, NULL);
  return 1;
#endif
}

static int word_is(const span *sp, const char *want) {
  size_t n = strlen(want);
  return sp->len == n && memcmp(sp->data, want, n) == 0;
}

int main(int argc, char **argv) {
  guatiao_alloc alloc = GUATIAO_ALLOC_MALLOC;
  guatiao_value answer = {0};
  guatiao_status st;

  if (argc < 4) {
    printf("FAIL: usage: %s <library> <library key> <provider key>\n", argv[0]);
    return 2;
  }
  guatiao_str library = s(argv[2]);
  guatiao_str provider = s(argv[3]);

  guatiao_registry *reg = guatiao_registry_new(s("record-host"), s("1.0"), &alloc);
  CHECK(reg != NULL, "a registry could not be created");
  if (!reg) {
    return 1;
  }
  st = guatiao_registry_load_file(reg, s(argv[1]), &alloc, &answer);
  CHECK(st == GUATIAO_OK && guatiao_map_find(&answer, s("loaded")) != NULL,
        "the library did not load: %d", (int)st);
  guatiao_value_free(&answer);

  size_t size = 0;
  const splitter_vtable *splitter =
      (const splitter_vtable *)guatiao_registry_provider_table(reg, provider, s("splitter"), &size);
  CHECK(splitter != NULL, "no splitter table");
  if (!splitter) {
    guatiao_registry_free(reg);
    return 1;
  }
  CHECK(size >= sizeof(splitter_vtable), "a table smaller than this file's: %zu", size);
  CHECK(splitter->header.floor_hash == splitter_vtable_FLOOR_HASH, "another declaration");
  void *ctx = guatiao_registry_provider_ctx(reg, provider);

  uint64_t before = 0;
  CHECK(splitter->released(ctx, &before) == GUATIAO_OK, "released refused");

  /* ---- the words, as spans lent into this stack ---------------------- */

  guatiao_provider_error err;
  memset(&err, 0, sizeof(err));
  guatiao_object object = {0};
  st = splitter->split(ctx, s("  one two  three four five "), &object, &err);
  CHECK(st == GUATIAO_OK, "split refused: %d", (int)st);
  if (st != GUATIAO_OK) {
    guatiao_registry_free(reg);
    return 1;
  }
  const spans_vtable *spans = (const spans_vtable *)object.table;
  CHECK(object.size >= sizeof(spans_vtable) &&
            spans->header.floor_hash == spans_vtable_FLOOR_HASH,
        "the object is not spans");

  held h;
  memset(&h, 0, sizeof(h));
  span batch[3];
  memset(batch, 0, sizeof(batch));
  uint64_t n = 0;
  guatiao_records_Span lent = {batch, 3};
  st = spans->next(object.ctx, lent, &n, &err);
  CHECK(st == GUATIAO_OK && n == 3, "first batch: %d, %llu", (int)st, (unsigned long long)n);
  CHECK(word_is(&batch[0], "one") && word_is(&batch[1], "two") && word_is(&batch[2], "three"),
        "the first three words");
  /* Kept for the other thread; the slots go back empty. */
  h.spans[h.len++] = batch[0];
  memset(&batch[0], 0, sizeof(span));

  /* The library releases what a slot held before writing it: of the two
   * slots written, the one still holding a span gives it back now. */
  st = spans->next(object.ctx, lent, &n, &err);
  CHECK(st == GUATIAO_OK && n == 2, "second batch: %d, %llu", (int)st, (unsigned long long)n);
  CHECK(word_is(&batch[0], "four") && word_is(&batch[1], "five"), "the last two words");
  CHECK(word_is(&batch[2], "three"), "an unwritten slot keeps its span");
  uint64_t during = 0;
  splitter->released(ctx, &during);
  CHECK(during - before == 1, "one span released by overwriting: %llu",
        (unsigned long long)(during - before));
  st = spans->next(object.ctx, lent, &n, &err);
  CHECK(st == GUATIAO_OK && n == 0, "the end: %d, %llu", (int)st, (unsigned long long)n);
  for (size_t i = 0; i < 3; i++) {
    h.spans[h.len++] = batch[i];
  }

  /* ---- the object goes, the spans outlive it ------------------------- */

  spans->destroy(object.ctx);
  CHECK(guatiao_registry_unload(reg, library) == GUATIAO_ERR_BUSY,
        "the library unloads while its spans are out");

  CHECK(on_another_thread(&h), "no thread");
  uint64_t after = 0;
  splitter->released(ctx, &after);
  CHECK(after - before == 5, "every span went back: %llu", (unsigned long long)(after - before));

  /* Records crossed: the library stays busy for good. */
  CHECK(guatiao_registry_unload(reg, library) == GUATIAO_ERR_BUSY,
        "the library unloads after records crossed");
  CHECK(guatiao_registry_unload_unchecked(reg, library) == GUATIAO_OK,
        "the host's word did not unload it");
  guatiao_registry_free(reg);

  if (failures) {
    printf("%d check(s) failed\n", failures);
    return 1;
  }
  printf("all checks passed\n");
  return 0;
}
