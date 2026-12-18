/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * C a test calls through .Call, as a library with threads of its own
 * would: it calls a greeter's `greet` slot on R's thread, from threads it
 * joins and from one it leaves running; destroys an object from another
 * thread; and runs greeter_caller_run and greeter_caller_wide, the Rust
 * callers of any greeter and any wide provider.
 * Exports are found at run time from the files the test names, so this
 * links nothing of guatiao.
 */

#define R_NO_REMAP
#include <R.h>
#include <Rinternals.h>
#include <string.h>

#include <guatiao.h>
#include <greeter_kind.h>

#ifdef _WIN32
#include <windows.h>
#else
#include <dlfcn.h>
#include <pthread.h>
#endif

typedef guatiao_status (*value_free_fn)(guatiao_value *value);
typedef guatiao_status (*caller_fn)(const guatiao_host_info *host, guatiao_str key, guatiao_str name,
                                    guatiao_value *out);
typedef guatiao_status (*wide_caller_fn)(const guatiao_host_info *host, guatiao_str key, guatiao_value *out);

static void *open_symbol(SEXP path, const char *name) {
  const char *p = CHAR(STRING_ELT(path, 0));
#ifdef _WIN32
  HMODULE h = LoadLibraryExA(p, NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
  return h ? (void *)GetProcAddress(h, name) : NULL;
#else
  void *h = dlopen(p, RTLD_NOW | RTLD_LOCAL);
  return h ? dlsym(h, name) : NULL;
#endif
}

static value_free_fn free_of(SEXP lib) {
  value_free_fn f;
  void *p = open_symbol(lib, "guatiao_value_free");
  if (!p) Rf_error("guatiao_value_free not found");
  memcpy(&f, &p, sizeof f);
  return f;
}

typedef struct job {
  const greeter_vtable *table;
  void *ctx;
  value_free_fn free_value;
  char name[64];
  char expect[64];
  int calls;
  int ok;
  int refused;
  int other;
  guatiao_status last;
  volatile int done;
} job;

static void call_greet(job *j) {
  guatiao_str name = {(const uint8_t *)j->name, strlen(j->name)};
  size_t want = strlen(j->expect);
  for (int i = 0; i < j->calls; i++) {
    guatiao_map out;
    guatiao_provider_error err;
    memset(&out, 0, sizeof out);
    memset(&err, 0, sizeof err);
    guatiao_status status = j->table->greet(j->ctx, name, &out, &err);
    j->last = status;
    if (status == GUATIAO_OK) {
      int ok = 0;
      for (size_t k = 0; k < out.len; k++) {
        const guatiao_entry *e = &out.ptr[k];
        if (e->key.len == 8 && memcmp(e->key.ptr, "greeting", 8) == 0 && e->value.tag == GUATIAO_STRING &&
            e->value.payload.text.len == want && memcmp(e->value.payload.text.ptr, j->expect, want) == 0) {
          ok = 1;
        }
      }
      guatiao_value answer;
      memset(&answer, 0, sizeof answer);
      answer.tag = GUATIAO_MAP;
      answer.payload.map = out;
      j->free_value(&answer);
      if (ok) j->ok++;
      else j->other++;
    } else {
      if (status == GUATIAO_ERR_UNSUPPORTED) j->refused++;
      else j->other++;
    }
    if (err.message.cap) {
      guatiao_value message;
      memset(&message, 0, sizeof message);
      message.tag = GUATIAO_STRING;
      message.payload.text = err.message;
      j->free_value(&message);
    }
  }
  j->done = 1;
}

#ifdef _WIN32
static DWORD WINAPI run(LPVOID p) {
  call_greet((job *)p);
  return 0;
}
#else
static void *run(void *p) {
  call_greet((job *)p);
  return NULL;
}
#endif

static void copy_text(char *dst, size_t cap, const char *src) {
  size_t n = strlen(src);
  if (n >= cap) n = cap - 1;
  memcpy(dst, src, n);
  dst[n] = '\0';
}

static void fill(job *j, SEXP lib, SEXP table, SEXP ctx, SEXP name, SEXP expect, int calls) {
  memset(j, 0, sizeof *j);
  j->table = (const greeter_vtable *)R_ExternalPtrAddr(table);
  j->ctx = R_ExternalPtrAddr(ctx);
  j->free_value = free_of(lib);
  copy_text(j->name, sizeof j->name, CHAR(STRING_ELT(name, 0)));
  copy_text(j->expect, sizeof j->expect, CHAR(STRING_ELT(expect, 0)));
  j->calls = calls;
}

/* Calls greet `calls` times on R's own thread, the way a host's call does. */
SEXP fx_greet_here(SEXP lib, SEXP table, SEXP ctx, SEXP name, SEXP expect, SEXP calls) {
  job j;
  fill(&j, lib, table, ctx, name, expect, Rf_asInteger(calls));
  call_greet(&j);
  SEXP out = PROTECT(Rf_allocVector(INTSXP, 4));
  INTEGER(out)[0] = j.ok;
  INTEGER(out)[1] = j.refused;
  INTEGER(out)[2] = j.other;
  INTEGER(out)[3] = (int)j.last;
  UNPROTECT(1);
  return out;
}

#define MAX_THREADS 16

/* From `threads` threads this waits for, each calling greet `calls` times. */
SEXP fx_greet_threads(SEXP lib, SEXP table, SEXP ctx, SEXP name, SEXP expect, SEXP threads, SEXP calls) {
  int n = Rf_asInteger(threads);
  if (n < 1 || n > MAX_THREADS) Rf_error("1 to %d threads", MAX_THREADS);
  job jobs[MAX_THREADS];
  for (int i = 0; i < n; i++) fill(&jobs[i], lib, table, ctx, name, expect, Rf_asInteger(calls));
#ifdef _WIN32
  HANDLE t[MAX_THREADS];
  for (int i = 0; i < n; i++) t[i] = CreateThread(NULL, 0, run, &jobs[i], 0, NULL);
  WaitForMultipleObjects((DWORD)n, t, TRUE, INFINITE);
  for (int i = 0; i < n; i++) CloseHandle(t[i]);
#else
  pthread_t t[MAX_THREADS];
  for (int i = 0; i < n; i++) pthread_create(&t[i], NULL, run, &jobs[i]);
  for (int i = 0; i < n; i++) pthread_join(t[i], NULL);
#endif
  SEXP out = PROTECT(Rf_allocVector(INTSXP, 3));
  INTEGER(out)[0] = INTEGER(out)[1] = INTEGER(out)[2] = 0;
  for (int i = 0; i < n; i++) {
    INTEGER(out)[0] += jobs[i].ok;
    INTEGER(out)[1] += jobs[i].refused;
    INTEGER(out)[2] += jobs[i].other;
  }
  UNPROTECT(1);
  return out;
}

static job detached;

/* One thread calling greet while R goes on; fx_detached says how it went. */
SEXP fx_greet_detached(SEXP lib, SEXP table, SEXP ctx, SEXP name, SEXP expect) {
  fill(&detached, lib, table, ctx, name, expect, 1);
#ifdef _WIN32
  HANDLE t = CreateThread(NULL, 0, run, &detached, 0, NULL);
  if (!t) Rf_error("no thread");
  CloseHandle(t);
#else
  pthread_t t;
  if (pthread_create(&t, NULL, run, &detached)) Rf_error("no thread");
  pthread_detach(t);
#endif
  return R_NilValue;
}

SEXP fx_detached(void) {
  if (!detached.done) return Rf_ScalarInteger(NA_INTEGER);
  return Rf_ScalarInteger((int)detached.last);
}

typedef struct destroy_job {
  guatiao_object object;
} destroy_job;

static void destroy_now(destroy_job *d) {
  void (*destroy)(void *ctx) = *(void (*const *)(void *))((const char *)d->object.table + 8);
  destroy(d->object.ctx);
}

#ifdef _WIN32
static DWORD WINAPI run_destroy(LPVOID p) {
  destroy_now((destroy_job *)p);
  return 0;
}
#else
static void *run_destroy(void *p) {
  destroy_now((destroy_job *)p);
  return NULL;
}
#endif

/* Destroys an object of an object kind from a thread this waits for. */
SEXP fx_destroy_on_thread(SEXP table, SEXP size, SEXP ctx) {
  destroy_job d;
  d.object.table = R_ExternalPtrAddr(table);
  d.object.size = (size_t)Rf_asReal(size);
  d.object.ctx = (void *)(uintptr_t)Rf_asReal(ctx);
#ifdef _WIN32
  HANDLE t = CreateThread(NULL, 0, run_destroy, &d, 0, NULL);
  WaitForSingleObject(t, INFINITE);
  CloseHandle(t);
#else
  pthread_t t;
  pthread_create(&t, NULL, run_destroy, &d);
  pthread_join(t, NULL);
#endif
  return R_NilValue;
}

/* greeter_caller_run from the library at `caller`, writing into `out`. */
SEXP fx_greeter_caller(SEXP caller, SEXP host, SEXP key, SEXP name, SEXP out) {
  void *p = open_symbol(caller, "greeter_caller_run");
  if (!p) Rf_error("greeter_caller_run not found");
  caller_fn run_caller;
  memcpy(&run_caller, &p, sizeof run_caller);
  const char *k = CHAR(STRING_ELT(key, 0));
  const char *n = CHAR(STRING_ELT(name, 0));
  guatiao_status st = run_caller((const guatiao_host_info *)R_ExternalPtrAddr(host), guatiao_str_from(k, strlen(k)),
                                 guatiao_str_from(n, strlen(n)), (guatiao_value *)R_ExternalPtrAddr(out));
  return Rf_ScalarInteger((int)st);
}

/* greeter_caller_wide from the library at `caller`, writing into `out`. */
SEXP fx_wide_caller(SEXP caller, SEXP host, SEXP key, SEXP out) {
  void *p = open_symbol(caller, "greeter_caller_wide");
  if (!p) Rf_error("greeter_caller_wide not found");
  wide_caller_fn run_caller;
  memcpy(&run_caller, &p, sizeof run_caller);
  const char *k = CHAR(STRING_ELT(key, 0));
  guatiao_status st = run_caller((const guatiao_host_info *)R_ExternalPtrAddr(host), guatiao_str_from(k, strlen(k)),
                                 (guatiao_value *)R_ExternalPtrAddr(out));
  return Rf_ScalarInteger((int)st);
}

/* greet with a carrier naming `alloc`: c(status, whether the answer's map
 * records that allocator); the answer is freed before this returns. */
SEXP fx_greet_into_alloc(SEXP lib, SEXP table, SEXP ctx, SEXP name, SEXP alloc) {
  value_free_fn free_value = free_of(lib);
  const greeter_vtable *t = (const greeter_vtable *)R_ExternalPtrAddr(table);
  const guatiao_alloc *a = (const guatiao_alloc *)R_ExternalPtrAddr(alloc);
  const char *n = CHAR(STRING_ELT(name, 0));
  guatiao_map out;
  memset(&out, 0, sizeof out);
  out.alloc = a;
  guatiao_provider_error err;
  memset(&err, 0, sizeof err);
  guatiao_status st = t->greet(R_ExternalPtrAddr(ctx), guatiao_str_from(n, strlen(n)), &out, &err);
  int same = st == GUATIAO_OK && out.alloc == a;
  if (st == GUATIAO_OK) {
    guatiao_value v;
    memset(&v, 0, sizeof v);
    v.tag = GUATIAO_MAP;
    v.payload.map = out;
    free_value(&v);
  }
  if (err.message.cap) {
    guatiao_value m;
    memset(&m, 0, sizeof m);
    m.tag = GUATIAO_STRING;
    m.payload.text = err.message;
    free_value(&m);
  }
  SEXP res = PROTECT(Rf_allocVector(INTSXP, 2));
  INTEGER(res)[0] = (int)st;
  INTEGER(res)[1] = same;
  UNPROTECT(1);
  return res;
}

/* A pair's `both(a, b)`, both handed over, called with `a` null and `b`
 * the map in the value at `handed`, left absent: the callee's from here. */
SEXP fx_both_after_null(SEXP table, SEXP ctx, SEXP handed) {
  typedef guatiao_status (*both_fn)(void *ctx, guatiao_map *a, guatiao_map *b, int64_t *out);
  both_fn both;
  memcpy(&both, (const char *)R_ExternalPtrAddr(table) + sizeof(guatiao_kind_header), sizeof both);
  guatiao_value *v = (guatiao_value *)R_ExternalPtrAddr(handed);
  guatiao_map m = v->payload.map;
  memset(v, 0, sizeof *v);
  int64_t out = 0;
  return Rf_ScalarInteger((int)both(R_ExternalPtrAddr(ctx), NULL, &m, &out));
}

static int listeners_destroyed = 0;
static void fx_listener_destroy(void *ctx) {
  (void)ctx;
  listeners_destroyed++;
}
static guatiao_status fx_listener_heard(void *ctx, guatiao_str what) {
  (void)ctx;
  (void)what;
  return GUATIAO_OK;
}
static const listener_vtable FX_LISTENER = {
    {(uint32_t)sizeof(listener_vtable), listener_vtable_FLOOR_HASH}, fx_listener_destroy, fx_listener_heard};

/* A pocket's `put(label, item)`: a label holding a NUL, which R refuses,
 * and a listener of this file's handed over after it. */
SEXP fx_put_refused(SEXP table, SEXP ctx) {
  typedef guatiao_status (*put_fn)(void *ctx, guatiao_str label, guatiao_object item, guatiao_provider_error *err);
  put_fn put;
  memcpy(&put, (const char *)R_ExternalPtrAddr(table) + sizeof(guatiao_kind_header), sizeof put);
  guatiao_object item = {&FX_LISTENER, sizeof FX_LISTENER, (void *)&listeners_destroyed};
  guatiao_provider_error err;
  memset(&err, 0, sizeof err);
  guatiao_status st = put(R_ExternalPtrAddr(ctx), guatiao_str_from("a\0b", 3), item, &err);
  if (err.message.cap) err.message.alloc->free(err.message.alloc->ctx, (void *)err.message.ptr, err.message.cap, 1);
  return Rf_ScalarInteger((int)st);
}

/* How many of this file's listeners were destroyed. */
SEXP fx_listeners_destroyed(void) { return Rf_ScalarInteger(listeners_destroyed); }

/* A library descriptor's own unload slot, asked directly. */
SEXP fx_library_unload(SEXP info) {
  const guatiao_library_info *i = (const guatiao_library_info *)R_ExternalPtrAddr(info);
  return Rf_ScalarInteger(i->unload ? (int)i->unload() : -1);
}

/* A provider's create slot given nowhere to write the instance. */
SEXP fx_create_null_out(SEXP lib, SEXP info, SEXP which, SEXP config) {
  value_free_fn free_value = free_of(lib);
  const guatiao_library_info *i = (const guatiao_library_info *)R_ExternalPtrAddr(info);
  const guatiao_provider_info *p =
      (const guatiao_provider_info *)((const char *)i->providers.ptr + i->providers.stride * (size_t)Rf_asInteger(which));
  guatiao_provider_error err;
  memset(&err, 0, sizeof err);
  guatiao_status st = p->create(p->ctx, (const guatiao_value *)R_ExternalPtrAddr(config), NULL, &err);
  if (err.message.cap) {
    guatiao_value m;
    memset(&m, 0, sizeof m);
    m.tag = GUATIAO_STRING;
    m.payload.text = err.message;
    free_value(&m);
  }
  return Rf_ScalarInteger((int)st);
}

/* A library's entry, called with no host: whether it answers a descriptor. */
SEXP fx_entry_answers(SEXP entry) {
  typedef const guatiao_library_info *(*entry_fn)(const guatiao_host_info *);
  entry_fn e;
  void *p = R_ExternalPtrAddr(entry);
  memcpy(&e, &p, sizeof e);
  return Rf_ScalarLogical(e(NULL) != NULL);
}

/* The C shelf's controls: `op` is take, put, refuse or closed. */
SEXP fx_shelf(SEXP path, SEXP op, SEXP arg) {
  const char *o = CHAR(STRING_ELT(op, 0));
  void *p = open_symbol(path, strcmp(o, "take") == 0     ? "shelf_take"
                              : strcmp(o, "put") == 0    ? "shelf_put"
                              : strcmp(o, "refuse") == 0 ? "shelf_refuse"
                                                         : "shelf_closed");
  if (!p) Rf_error("no such control");
  if (strcmp(o, "closed") == 0) {
    int (*f)(int);
    memcpy(&f, &p, sizeof f);
    return Rf_ScalarInteger(f(Rf_asInteger(arg)));
  }
  if (strcmp(o, "refuse") == 0) {
    void (*f)(bool);
    memcpy(&f, &p, sizeof f);
    f(Rf_asLogical(arg) == 1);
    return R_NilValue;
  }
  void (*f)(int);
  memcpy(&f, &p, sizeof f);
  f(Rf_asInteger(arg));
  return R_NilValue;
}

/* How many times any `create` of the catalog library was called. */
SEXP fx_catalog_built(SEXP path) {
  void *p = open_symbol(path, "catalog_built");
  if (!p) Rf_error("no such control");
  int (*f)(void);
  memcpy(&f, &p, sizeof f);
  return Rf_ScalarInteger(f());
}

/* ---- watching allocator and wiping checks -------------------------------- */

typedef guatiao_status (*alloc_default_fn)(guatiao_alloc *out);
typedef bool (*alloc_is_wiping_fn)(const guatiao_alloc *alloc);

typedef struct fx_watching {
  guatiao_alloc alloc; /* first field: gt_alloc_arg reads it as guatiao_alloc * */
  guatiao_alloc base;
  char needle[64];
  size_t needle_len;
  int hits;
} fx_watching;

static void *fx_watch_alloc(void *ctx, size_t size, size_t align) {
  fx_watching *w = (fx_watching *)ctx;
  return w->base.alloc(w->base.ctx, size, align);
}

static void fx_watch_free(void *ctx, void *p, size_t size, size_t align) {
  fx_watching *w = (fx_watching *)ctx;
  if (p && w->needle_len > 0 && size >= w->needle_len) {
    const uint8_t *bytes = (const uint8_t *)p;
    for (size_t i = 0; i <= size - w->needle_len; i++) {
      if (memcmp(bytes + i, w->needle, w->needle_len) == 0) {
        w->hits++;
        break;
      }
    }
  }
  w->base.free(w->base.ctx, p, size, align);
}

static void fx_watch_finalize(SEXP x) {
  fx_watching *w = (fx_watching *)R_ExternalPtrAddr(x);
  free(w);
  R_ClearExternalPtr(x);
}

SEXP fx_watching_new(SEXP lib, SEXP needle) {
  void *p = open_symbol(lib, "guatiao_alloc_default");
  if (!p) Rf_error("guatiao_alloc_default not found");
  alloc_default_fn get_def;
  memcpy(&get_def, &p, sizeof get_def);
  fx_watching *w = (fx_watching *)calloc(1, sizeof(fx_watching));
  if (!w) Rf_error("out of memory");
  if (get_def(&w->base) != GUATIAO_OK) {
    free(w);
    Rf_error("guatiao_alloc_default failed");
  }
  const char *s = CHAR(STRING_ELT(needle, 0));
  size_t n = strlen(s);
  if (n >= sizeof w->needle) n = sizeof w->needle - 1;
  memcpy(w->needle, s, n);
  w->needle_len = n;
  w->alloc.struct_size = (uint32_t)sizeof(guatiao_alloc);
  w->alloc.ctx = w;
  w->alloc.alloc = fx_watch_alloc;
  w->alloc.free = fx_watch_free;
  w->alloc.release = NULL;
  w->alloc.flags = 0;
  SEXP xp = PROTECT(R_MakeExternalPtr(&w->alloc, R_NilValue, R_NilValue));
  R_RegisterCFinalizerEx(xp, fx_watch_finalize, TRUE);
  UNPROTECT(1);
  return xp;
}

/* Sets the allocator's `flags` word: what a caller claiming GUATIAO_ALLOC_WIPES writes. */
SEXP fx_watching_flags(SEXP xp, SEXP flags) {
  fx_watching *w = (fx_watching *)R_ExternalPtrAddr(xp);
  w->alloc.flags = (uint32_t)Rf_asInteger(flags);
  return R_NilValue;
}

SEXP fx_watching_hits(SEXP xp) {
  fx_watching *w = (fx_watching *)R_ExternalPtrAddr(xp);
  return Rf_ScalarInteger(w ? w->hits : -1);
}

SEXP fx_alloc_is_wiping(SEXP lib, SEXP alloc) {
  void *p = open_symbol(lib, "guatiao_alloc_is_wiping");
  if (!p) Rf_error("guatiao_alloc_is_wiping not found");
  alloc_is_wiping_fn fn;
  memcpy(&fn, &p, sizeof fn);
  return Rf_ScalarLogical(fn((const guatiao_alloc *)R_ExternalPtrAddr(alloc)) ? 1 : 0);
}

SEXP fx_node_alloc_is_wiping(SEXP lib, SEXP node) {
  void *p = open_symbol(lib, "guatiao_alloc_is_wiping");
  if (!p) Rf_error("guatiao_alloc_is_wiping not found");
  alloc_is_wiping_fn fn;
  memcpy(&fn, &p, sizeof fn);
  const guatiao_value *v = (const guatiao_value *)R_ExternalPtrAddr(node);
  const guatiao_alloc *a = NULL;
  switch (v->tag) {
  case GUATIAO_MAP: a = v->payload.map.alloc; break;
  case GUATIAO_LIST: a = v->payload.list.alloc; break;
  case GUATIAO_STRING:
  case GUATIAO_NUMBER: a = v->payload.text.alloc; break;
  case GUATIAO_BYTES: a = v->payload.bytes.alloc; break;
  default: break;
  }
  return Rf_ScalarLogical(fn(a) ? 1 : 0);
}

SEXP fx_vault_pin_is_wiping(SEXP lib, SEXP table, SEXP ctx) {
  void *p = open_symbol(lib, "guatiao_alloc_is_wiping");
  if (!p) Rf_error("guatiao_alloc_is_wiping not found");
  alloc_is_wiping_fn fn;
  memcpy(&fn, &p, sizeof fn);
  value_free_fn free_value = free_of(lib);
  typedef guatiao_status (*pin_fn)(void *ctx, guatiao_string *out);
  pin_fn pin;
  memcpy(&pin, (const char *)R_ExternalPtrAddr(table) + sizeof(guatiao_kind_header) + sizeof(void *), sizeof pin);
  guatiao_string out;
  memset(&out, 0, sizeof out);
  guatiao_status st = pin(R_ExternalPtrAddr(ctx), &out);
  int wiping = st == GUATIAO_OK && fn(out.alloc);
  if (st == GUATIAO_OK) {
    guatiao_value v;
    memset(&v, 0, sizeof v);
    v.tag = GUATIAO_STRING;
    v.payload.text = out;
    free_value(&v);
  }
  return Rf_ScalarLogical(wiping ? 1 : 0);
}

/* The vault's read_secret called with a carrier that names no allocator:
 * whether the map it answers records the wiping allocator. */
SEXP fx_vault_read_bare_carrier(SEXP lib, SEXP table, SEXP ctx, SEXP key) {
  void *p = open_symbol(lib, "guatiao_alloc_is_wiping");
  if (!p) Rf_error("guatiao_alloc_is_wiping not found");
  alloc_is_wiping_fn fn;
  memcpy(&fn, &p, sizeof fn);
  value_free_fn free_value = free_of(lib);
  typedef guatiao_status (*read_fn)(void *ctx, guatiao_str key, guatiao_map *out, guatiao_provider_error *err);
  read_fn read;
  memcpy(&read, (const char *)R_ExternalPtrAddr(table) + sizeof(guatiao_kind_header), sizeof read);
  const char *k = CHAR(STRING_ELT(key, 0));
  guatiao_map out;
  memset(&out, 0, sizeof out);
  guatiao_provider_error err;
  memset(&err, 0, sizeof err);
  guatiao_status st = read(R_ExternalPtrAddr(ctx), guatiao_str_from(k, strlen(k)), &out, &err);
  int wiping = st == GUATIAO_OK && fn(out.alloc);
  if (st == GUATIAO_OK) {
    guatiao_value v;
    memset(&v, 0, sizeof v);
    v.tag = GUATIAO_MAP;
    v.payload.map = out;
    free_value(&v);
  }
  if (err.message.cap) {
    guatiao_value m;
    memset(&m, 0, sizeof m);
    m.tag = GUATIAO_STRING;
    m.payload.text = err.message;
    free_value(&m);
  }
  return Rf_ScalarLogical(wiping ? 1 : 0);
}

/* ---- a refusing sensitive provider and an argument probe ------------------ */

typedef guatiao_status (*clone_fn)(const guatiao_alloc *alloc, const guatiao_value *src, guatiao_value *out);

typedef struct fx_refuser {
  clone_fn clone;
  fx_watching *watching;
  const guatiao_value *tmpl_map;
  const guatiao_value *tmpl_list;
  const guatiao_value *tmpl_text;
} fx_refuser;

typedef struct fx_refuser_table {
  guatiao_kind_header header;
  void *slots[4];
} fx_refuser_table;

/* The words a refusal carries, built in the watching allocator. */
static guatiao_status fx_refuse(fx_refuser *r, guatiao_provider_error *err) {
  const guatiao_alloc *a = &r->watching->alloc;
  size_t n = r->watching->needle_len;
  uint8_t *p = (uint8_t *)a->alloc(a->ctx, n, 1);
  if (!p) return GUATIAO_ERR_ALLOC;
  memcpy(p, r->watching->needle, n);
  err->message.ptr = p;
  err->message.len = n;
  err->message.cap = n;
  err->message.alloc = a;
  err->status = GUATIAO_ERR_BAD_VALUE;
  return GUATIAO_ERR_BAD_VALUE;
}

static guatiao_status fx_refuse_with(fx_refuser *r, const guatiao_value *tmpl, guatiao_value *answer,
                                     guatiao_provider_error *err) {
  memset(answer, 0, sizeof *answer);
  if (r->clone(&r->watching->alloc, tmpl, answer) != GUATIAO_OK) memset(answer, 0, sizeof *answer);
  return fx_refuse(r, err);
}

static guatiao_status fx_refuser_map(void *ctx, guatiao_str key, guatiao_map *out, guatiao_provider_error *err) {
  (void)key;
  fx_refuser *r = (fx_refuser *)ctx;
  guatiao_value v;
  guatiao_status st = fx_refuse_with(r, r->tmpl_map, &v, err);
  if (v.tag == GUATIAO_MAP) *out = v.payload.map;
  return st;
}

static guatiao_status fx_refuser_list(void *ctx, guatiao_str key, guatiao_list *out, guatiao_provider_error *err) {
  (void)key;
  fx_refuser *r = (fx_refuser *)ctx;
  guatiao_value v;
  guatiao_status st = fx_refuse_with(r, r->tmpl_list, &v, err);
  if (v.tag == GUATIAO_LIST) *out = v.payload.list;
  return st;
}

static guatiao_status fx_refuser_text(void *ctx, guatiao_str key, guatiao_string *out, guatiao_provider_error *err) {
  (void)key;
  fx_refuser *r = (fx_refuser *)ctx;
  guatiao_value v;
  guatiao_status st = fx_refuse_with(r, r->tmpl_text, &v, err);
  if (v.tag == GUATIAO_STRING) *out = v.payload.text;
  return st;
}

static guatiao_status fx_refuser_value(void *ctx, guatiao_str key, guatiao_value *out, guatiao_provider_error *err) {
  (void)key;
  fx_refuser *r = (fx_refuser *)ctx;
  return fx_refuse_with(r, r->tmpl_map, out, err);
}

/* A provider table whose four slots (map, list, text and value answers)
 * each write an answer and a message holding the watching needle, then
 * refuse. list(table, size, ctx). */
SEXP fx_refuser_new(SEXP lib, SEXP watching, SEXP tmpl_map, SEXP tmpl_list, SEXP tmpl_text) {
  void *p = open_symbol(lib, "guatiao_value_clone");
  if (!p) Rf_error("guatiao_value_clone not found");
  fx_refuser *r = (fx_refuser *)calloc(1, sizeof(fx_refuser));
  fx_refuser_table *t = (fx_refuser_table *)calloc(1, sizeof(fx_refuser_table));
  if (!r || !t) Rf_error("out of memory");
  memcpy(&r->clone, &p, sizeof r->clone);
  r->watching = (fx_watching *)R_ExternalPtrAddr(watching);
  r->tmpl_map = (const guatiao_value *)R_ExternalPtrAddr(tmpl_map);
  r->tmpl_list = (const guatiao_value *)R_ExternalPtrAddr(tmpl_list);
  r->tmpl_text = (const guatiao_value *)R_ExternalPtrAddr(tmpl_text);
  t->header.struct_size = (uint32_t)sizeof *t;
  t->slots[0] = (void *)fx_refuser_map;
  t->slots[1] = (void *)fx_refuser_list;
  t->slots[2] = (void *)fx_refuser_text;
  t->slots[3] = (void *)fx_refuser_value;
  SEXP out = PROTECT(Rf_allocVector(VECSXP, 3));
  SET_VECTOR_ELT(out, 0, R_MakeExternalPtr(t, R_NilValue, R_NilValue));
  SET_VECTOR_ELT(out, 1, Rf_ScalarReal((double)sizeof *t));
  SET_VECTOR_ELT(out, 2, R_MakeExternalPtr(r, R_NilValue, R_NilValue));
  UNPROTECT(1);
  return out;
}

/* What a served slot's refusal looks like to its caller: whether the
 * message is in the wiping allocator, and whether it holds any words. */
SEXP fx_refusal_in_wiping(SEXP lib, SEXP table, SEXP ctx, SEXP key) {
  void *p = open_symbol(lib, "guatiao_alloc_is_wiping");
  if (!p) Rf_error("guatiao_alloc_is_wiping not found");
  alloc_is_wiping_fn fn;
  memcpy(&fn, &p, sizeof fn);
  value_free_fn free_value = free_of(lib);
  typedef guatiao_status (*read_fn)(void *ctx, guatiao_str key, guatiao_map *out, guatiao_provider_error *err);
  read_fn read;
  memcpy(&read, (const char *)R_ExternalPtrAddr(table) + sizeof(guatiao_kind_header), sizeof read);
  const char *k = CHAR(STRING_ELT(key, 0));
  guatiao_map out;
  memset(&out, 0, sizeof out);
  guatiao_provider_error err;
  memset(&err, 0, sizeof err);
  guatiao_status st = read(R_ExternalPtrAddr(ctx), guatiao_str_from(k, strlen(k)), &out, &err);
  int in_wiping = st != GUATIAO_OK && err.message.len > 0 && fn(err.message.alloc);
  if (err.message.cap) {
    guatiao_value m;
    memset(&m, 0, sizeof m);
    m.tag = GUATIAO_STRING;
    m.payload.text = err.message;
    free_value(&m);
  }
  return Rf_ScalarLogical(in_wiping ? 1 : 0);
}

/* A slot taking text and bytes that notes where each argument lives. */
typedef struct fx_args {
  const uint8_t *text;
  size_t text_len;
  const uint8_t *bytes;
  size_t bytes_len;
  int intact;
  int apart; /* neither block is R's own string or raw vector */
  const void *r_text;
  const void *r_bytes;
  char needle[64];
  size_t needle_len;
} fx_args;

typedef struct fx_args_table {
  guatiao_kind_header header;
  void *slots[1];
} fx_args_table;

static int fx_holds(const uint8_t *p, size_t len, const char *needle, size_t n) {
  if (!p || n == 0 || len < n) return 0;
  for (size_t i = 0; i + n <= len; i++)
    if (memcmp(p + i, needle, n) == 0) return 1;
  return 0;
}

static guatiao_status fx_args_probe(void *ctx, guatiao_str text, guatiao_bytes blob) {
  fx_args *a = (fx_args *)ctx;
  a->text = text.ptr;
  a->text_len = text.len;
  a->bytes = blob.ptr;
  a->bytes_len = blob.len;
  a->intact = fx_holds(text.ptr, text.len, a->needle, a->needle_len) && fx_holds(blob.ptr, blob.len, a->needle, a->needle_len);
  a->apart = (const void *)text.ptr != a->r_text && (const void *)blob.ptr != a->r_bytes;
  return GUATIAO_OK;
}

SEXP fx_args_new(SEXP needle) {
  fx_args *a = (fx_args *)calloc(1, sizeof(fx_args));
  fx_args_table *t = (fx_args_table *)calloc(1, sizeof(fx_args_table));
  if (!a || !t) Rf_error("out of memory");
  const char *s = CHAR(STRING_ELT(needle, 0));
  a->needle_len = strlen(s) < sizeof a->needle ? strlen(s) : sizeof a->needle - 1;
  memcpy(a->needle, s, a->needle_len);
  t->header.struct_size = (uint32_t)sizeof *t;
  t->slots[0] = (void *)fx_args_probe;
  SEXP out = PROTECT(Rf_allocVector(VECSXP, 3));
  SET_VECTOR_ELT(out, 0, R_MakeExternalPtr(t, R_NilValue, R_NilValue));
  SET_VECTOR_ELT(out, 1, Rf_ScalarReal((double)sizeof *t));
  SET_VECTOR_ELT(out, 2, R_MakeExternalPtr(a, R_NilValue, R_NilValue));
  UNPROTECT(1);
  return out;
}

/* Notes the addresses R itself holds for the strings it will pass. */
SEXP fx_args_note(SEXP ctx, SEXP text, SEXP blob) {
  fx_args *a = (fx_args *)R_ExternalPtrAddr(ctx);
  a->r_text = CHAR(STRING_ELT(text, 0));
  a->r_bytes = RAW(blob);
  return R_NilValue;
}

/* What the slot saw during the call: the secret intact, in blocks that are not R's own. */
SEXP fx_args_seen(SEXP ctx) {
  fx_args *a = (fx_args *)R_ExternalPtrAddr(ctx);
  SEXP out = PROTECT(Rf_allocVector(LGLSXP, 2));
  LOGICAL(out)[0] = a->intact;
  LOGICAL(out)[1] = a->apart;
  UNPROTECT(1);
  return out;
}
