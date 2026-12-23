/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * A LIBRARY, written in C, lending records: the words of a text, as
 * spans this file owns.
 *
 * `split` answers a `spans` object; its `next` writes spans into the
 * caller's slice. Each span's bytes come from this file's malloc and go
 * back through SPAN_OWNER.release, this file's own function, on whatever
 * thread drops the span last -- after the object that wrote it is
 * destroyed, as the host's tests do. Because of that, once a span has
 * crossed, this file's `unload` slot answers GUATIAO_ERR_BUSY for good:
 * the host cannot see who still holds one.
 */

#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

#include "record_kind.h"

#if defined(_WIN32)
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
#endif

/* How many spans this file has taken back, and whether one ever crossed. */
static atomic_ullong RELEASED = 0;
static atomic_bool LENT = false;
/* Objects alive: a library holds its code mapped while they are. */
static atomic_llong OBJECTS = 0;

static void release(uint8_t *data, size_t len) {
  (void)len;
  free(data);
  atomic_fetch_add(&RELEASED, 1);
}

static const span_owner SPAN_OWNER = {sizeof(span_owner), release};

/* Gives back what a span holds, if anything, and leaves it empty. */
static void drop_span(span *s) {
  if (s->owner && s->owner->size >= sizeof(span_owner) && s->owner->release) {
    s->owner->release(s->data, s->len);
  }
  s->data = NULL;
  s->len = 0;
  s->owner = NULL;
}

/* ---- the spans object -------------------------------------------------- */

typedef struct pieces {
  char *text;
  size_t len;
  size_t at;
} pieces;

static void pieces_destroy(void *ctx) {
  pieces *p = (pieces *)ctx;
  free(p->text);
  free(p);
  atomic_fetch_sub(&OBJECTS, 1);
}

static int is_space(char c) { return c == ' ' || c == '\t' || c == '\n' || c == '\r'; }

static guatiao_status refuse(guatiao_provider_error *err, guatiao_status status,
                             const char *why) {
  err->status = status;
  err->message.ptr = (uint8_t *)why;
  err->message.len = strlen(why);
  err->message.cap = 0;
  err->message.alloc = NULL;
  return status;
}

static guatiao_status pieces_next(void *ctx, guatiao_records_Span spans, uint64_t *out,
                                  guatiao_provider_error *err) {
  pieces *p = (pieces *)ctx;
  uint64_t written = 0;
  for (size_t i = 0; i < spans.len; i++) {
    while (p->at < p->len && is_space(p->text[p->at])) {
      p->at++;
    }
    if (p->at == p->len) {
      break;
    }
    size_t start = p->at;
    while (p->at < p->len && !is_space(p->text[p->at])) {
      p->at++;
    }
    size_t n = p->at - start;
    uint8_t *word = (uint8_t *)malloc(n);
    if (!word) {
      *out = written;
      return refuse(err, GUATIAO_ERR_ALLOC, "no memory for a word");
    }
    memcpy(word, p->text + start, n);
    /* The slot's span is released before it is overwritten. */
    drop_span(&spans.ptr[i]);
    atomic_store(&LENT, true);
    spans.ptr[i].data = word;
    spans.ptr[i].len = n;
    spans.ptr[i].owner = &SPAN_OWNER;
    written++;
  }
  *out = written;
  return GUATIAO_OK;
}

static const spans_vtable SPANS = {
    {(uint32_t)sizeof(spans_vtable), spans_vtable_FLOOR_HASH},
    pieces_destroy,
    pieces_next,
};

/* ---- the splitter ------------------------------------------------------ */

static guatiao_status split(void *ctx, guatiao_str text, guatiao_object *out,
                            guatiao_provider_error *err) {
  (void)ctx;
  pieces *p = (pieces *)calloc(1, sizeof(pieces));
  char *copy = (char *)malloc(text.len ? text.len : 1);
  if (!p || !copy) {
    free(p);
    free(copy);
    return refuse(err, GUATIAO_ERR_ALLOC, "no memory for the text");
  }
  if (text.len) {
    memcpy(copy, text.ptr, text.len);
  }
  p->text = copy;
  p->len = text.len;
  atomic_fetch_add(&OBJECTS, 1);
  out->table = &SPANS;
  out->size = sizeof(spans_vtable);
  out->ctx = p;
  return GUATIAO_OK;
}

static guatiao_status released(void *ctx, uint64_t *out) {
  (void)ctx;
  *out = (uint64_t)atomic_load(&RELEASED);
  return GUATIAO_OK;
}

static const splitter_vtable SPLITTER = {
    {(uint32_t)sizeof(splitter_vtable), splitter_vtable_FLOOR_HASH},
    split,
    released,
};

/* ---- the envelope ------------------------------------------------------ */

/* Busy while an object is alive, and for good once a span has crossed. */
static guatiao_status unload(void) {
  if (atomic_load(&OBJECTS) != 0 || atomic_load(&LENT)) {
    return GUATIAO_ERR_BUSY;
  }
  return GUATIAO_OK;
}

static const guatiao_str KINDS[] = {{(const uint8_t *)"splitter", 8}};

static const guatiao_kind_table TABLES[] = {{
    (uint32_t)sizeof(guatiao_kind_table),
    (uint32_t)sizeof(splitter_vtable),
    {(const uint8_t *)"splitter", 8},
    &SPLITTER,
}};

static guatiao_provider_info PROVIDER;
static guatiao_library_info LIBRARY;

EXPORT const char guatiao_declares[] = "kind=splitter\0";

EXPORT const guatiao_library_info *guatiao_library_entry(const guatiao_host_info *host) {
  if (!host || host->abi_version != GUATIAO_ABI_VERSION) {
    return NULL;
  }
  memset(&PROVIDER, 0, sizeof(PROVIDER));
  PROVIDER.struct_size = (uint32_t)sizeof(guatiao_provider_info);
  PROVIDER.kinds.ptr = KINDS;
  PROVIDER.kinds.len = 1;
  PROVIDER.id = guatiao_cstr("c_words");
  PROVIDER.display_name = guatiao_cstr("Words, in C");
  PROVIDER.version = guatiao_cstr("1.0");
  PROVIDER.tables.ptr = TABLES;
  PROVIDER.tables.len = 1;
  PROVIDER.tables.stride = sizeof(guatiao_kind_table);

  memset(&LIBRARY, 0, sizeof(LIBRARY));
  LIBRARY.struct_size = (uint32_t)sizeof(guatiao_library_info);
  LIBRARY.abi_version = GUATIAO_ABI_VERSION;
  LIBRARY.id = guatiao_cstr("record_words_c");
  LIBRARY.version = guatiao_cstr("1.0");
  LIBRARY.providers.ptr = &PROVIDER;
  LIBRARY.providers.len = 1;
  LIBRARY.providers.stride = sizeof(guatiao_provider_info);
  LIBRARY.unload = unload;
  return &LIBRARY;
}
