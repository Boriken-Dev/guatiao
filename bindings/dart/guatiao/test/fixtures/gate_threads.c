/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/* A host that calls what a Dart isolate serves from a thread of its own,
 * for gate_test.dart: one call per gt_call, made on a new thread
 * (gt_start, gt_run) or on the calling one (gt_here). */

#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "guatiao.h"

#ifdef _WIN32
#include <windows.h>
#define EXPORT __declspec(dllexport)
static uint64_t now_ns(void) {
  LARGE_INTEGER f, c;
  QueryPerformanceFrequency(&f);
  QueryPerformanceCounter(&c);
  return (uint64_t)(c.QuadPart / f.QuadPart) * 1000000000ull +
         (uint64_t)(c.QuadPart % f.QuadPart) * 1000000000ull / (uint64_t)f.QuadPart;
}
static void pause_ms(int ms) { Sleep((DWORD)ms); }
static DWORD WINAPI thread_main(LPVOID p);
static void start_thread(void *arg) { CloseHandle(CreateThread(NULL, 0, thread_main, arg, 0, NULL)); }
#define THREAD_RETURN DWORD WINAPI
#define THREAD_DONE 0
#else
#include <pthread.h>
#include <time.h>
#define EXPORT __attribute__((visibility("default")))
static uint64_t now_ns(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return (uint64_t)t.tv_sec * 1000000000ull + (uint64_t)t.tv_nsec;
}
static void pause_ms(int ms) {
  struct timespec t = {ms / 1000, (long)(ms % 1000) * 1000000L};
  nanosleep(&t, NULL);
}
static void *thread_main(void *p);
static void start_thread(void *arg) {
  pthread_t t;
  pthread_create(&t, NULL, thread_main, arg);
  pthread_detach(t);
}
#define THREAD_RETURN void *
#define THREAD_DONE NULL
#endif

/* The shapes of what a Dart isolate serves. */
enum {
  GT_COUNT = 0,            /* uint32_t (void *ctx, int64_t *out): a value slot */
  GT_HEARD = 1,            /* uint32_t (void *ctx, guatiao_str text): a slot with no answer */
  GT_DESTROY = 2,          /* void (void *ctx): an object's destroy */
  GT_AVAILABLE = 3,        /* bool (void *ctx, guatiao_str *reason) */
  GT_CREATE = 4,           /* uint32_t (void *ctx, const guatiao_value *config, void **out, guatiao_provider_error *err) */
  GT_DESTROY_INSTANCE = 5, /* void (void *ctx, void *instance) */
};

typedef struct gt_call {
  int32_t shape;
  void *fn;
  void *ctx;
  void *arg;
  uint32_t status;
  int64_t out;
  void *made;
  uint64_t elapsed_ns;
  atomic_int done;
} gt_call;

EXPORT gt_call *gt_new(int32_t shape, void *fn, void *ctx, void *arg) {
  gt_call *c = calloc(1, sizeof *c);
  c->shape = shape;
  c->fn = fn;
  c->ctx = ctx;
  c->arg = arg;
  return c;
}
EXPORT void gt_free(gt_call *c) { free(c); }
EXPORT int32_t gt_done(gt_call *c) { return atomic_load(&c->done); }
EXPORT uint32_t gt_status(gt_call *c) { return c->status; }
EXPORT int64_t gt_out(gt_call *c) { return c->out; }
EXPORT void *gt_made(gt_call *c) { return c->made; }
EXPORT int64_t gt_elapsed_ms(gt_call *c) { return (int64_t)(c->elapsed_ns / 1000000u); }

/* Makes the call; for a void one the status is 0, for a bool 1 or 0. */
static void call(gt_call *c) {
  static const char text[] = "from a thread";
  uint64_t start = now_ns();
  switch (c->shape) {
  case GT_COUNT:
    c->status = ((uint32_t (*)(void *, int64_t *))c->fn)(c->ctx, &c->out);
    break;
  case GT_HEARD: {
    guatiao_str s = {(const uint8_t *)text, sizeof text - 1};
    c->status = ((uint32_t (*)(void *, guatiao_str))c->fn)(c->ctx, s);
    break;
  }
  case GT_DESTROY:
    ((void (*)(void *))c->fn)(c->ctx);
    break;
  case GT_AVAILABLE: {
    guatiao_str reason = {NULL, 0};
    c->status = ((bool (*)(void *, guatiao_str *))c->fn)(c->ctx, &reason) ? 1u : 0u;
    c->out = (int64_t)reason.len;
    break;
  }
  case GT_CREATE: {
    guatiao_provider_error err;
    memset(&err, 0, sizeof err);
    c->status = ((uint32_t (*)(void *, const guatiao_value *, void **, guatiao_provider_error *))c->fn)(
        c->ctx, (const guatiao_value *)c->arg, &c->made, &err);
    c->out = (int64_t)err.status;
    break;
  }
  case GT_DESTROY_INSTANCE:
    ((void (*)(void *, void *))c->fn)(c->ctx, c->arg);
    break;
  }
  c->elapsed_ns = now_ns() - start;
  atomic_store(&c->done, 1);
}

static THREAD_RETURN thread_main(void *p) {
  call((gt_call *)p);
  return THREAD_DONE;
}

/* The call on a new thread; returns at once. */
EXPORT void gt_start(gt_call *c) { start_thread(c); }

/* The call on a new thread, waited for here up to wait_ms: what a host
   does when the isolate's call into it waits for a thread of its own.
   Answers whether the thread finished. */
EXPORT int32_t gt_run(gt_call *c, int32_t wait_ms) {
  start_thread(c);
  for (int32_t waited = 0; waited < wait_ms && !atomic_load(&c->done); waited++) pause_ms(1);
  return atomic_load(&c->done);
}

/* The call on this thread. */
EXPORT void gt_here(gt_call *c) { call(c); }
