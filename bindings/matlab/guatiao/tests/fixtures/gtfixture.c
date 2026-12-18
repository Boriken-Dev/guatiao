/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * A MEX file a test calls as a library with threads of its own would: it
 * calls a greeter's `greet` slot on the interpreter's thread, from threads
 * it joins and from one it leaves running; destroys an object from another
 * thread; and runs greeter_caller_run and greeter_caller_wide, the Rust
 * callers of any greeter and of any provider of the wide kind.
 * Exports are found at run time from the files the test names, so this
 * links nothing of guatiao. Addresses cross as uint64 scalars.
 */

#include <stdio.h>
#include <string.h>

#include "mex.h"

#include <greeter_kind.h>
#include <guatiao.h>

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

static char failure[256];

static void *open_symbol(const mxArray *path, const char *name) {
  char p[4096];
  if (!mxIsChar(path) || mxGetString(path, p, sizeof p)) return NULL;
#ifdef _WIN32
  HMODULE h = LoadLibraryExA(p, NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
  return h ? (void *)GetProcAddress(h, name) : NULL;
#else
  void *h = dlopen(p, RTLD_NOW | RTLD_LOCAL);
  return h ? dlsym(h, name) : NULL;
#endif
}

static void *addr(const mxArray *a) {
  if (!a || mxGetNumberOfElements(a) != 1) return NULL;
  if (mxGetClassID(a) == mxUINT64_CLASS) return (void *)(uintptr_t) * (const uint64_t *)mxGetData(a);
  return (void *)(uintptr_t)mxGetScalar(a);
}

static value_free_fn free_of(const mxArray *lib) {
  value_free_fn f = NULL;
  void *p = open_symbol(lib, "guatiao_value_free");
  if (p) memcpy(&f, &p, sizeof f);
  return f;
}

typedef guatiao_status (*fx_alloc_wiping_fn)(guatiao_alloc *);
typedef bool (*fx_alloc_is_wiping_fn)(const guatiao_alloc *);
typedef bool (*fx_value_is_sensitive_fn)(const guatiao_value *);
typedef guatiao_status (*fx_value_wipe_fn)(guatiao_value *);
typedef guatiao_status (*fx_value_string_fn)(const guatiao_alloc *, guatiao_str, guatiao_value *);
typedef guatiao_status (*fx_value_map_fn)(const guatiao_alloc *, guatiao_value *);
typedef guatiao_status (*fx_map_set_fn)(const guatiao_alloc *, guatiao_value *, guatiao_str, guatiao_value *);

#define FX_SYM(lib, name, out)              \
  do {                                      \
    void *sym_ = open_symbol((lib), (name)); \
    if (sym_) memcpy(&(out), &sym_, sizeof(out)); \
  } while (0)

typedef struct watch_ctx {
  const char *needle;
  size_t needle_len;
  int freed;
  int cleared;
  size_t live;
} watch_ctx;

static void *watch_alloc_fn(void *ctx, size_t size, size_t align) {
  (void)align;
  watch_ctx *w = (watch_ctx *)ctx;
  w->live++;
  return calloc(1, size ? size : 1);
}

static void watch_free_fn(void *ctx, void *ptr, size_t size, size_t align) {
  (void)align;
  watch_ctx *w = (watch_ctx *)ctx;
  w->freed++;
  if (w->live > 0) w->live--;
  if (ptr && w->needle && size >= w->needle_len) {
    const uint8_t *b = (const uint8_t *)ptr;
    int found = 0;
    for (size_t i = 0; i + w->needle_len <= size; i++) {
      if (memcmp(b + i, w->needle, w->needle_len) == 0) {
        found = 1;
        break;
      }
    }
    if (!found) w->cleared = 1;
  }
  free(ptr);
}

static watch_ctx c_vault_watch = {NULL, 0, 0, 0, 0};
static size_t c_vault_leaked; /* blocks given back still holding a secret the C provider wrote */

static void vault_free_fn(void *ctx, void *ptr, size_t size, size_t align) {
  static const char *const secrets[] = {"c-secret", "c-map-secret", "c-pin-777", "c-refusal-words"};
  const uint8_t *b = (const uint8_t *)ptr;
  for (size_t k = 0; ptr && k < sizeof secrets / sizeof *secrets; k++) {
    size_t n = strlen(secrets[k]);
    for (size_t i = 0; i + n <= size; i++)
      if (memcmp(b + i, secrets[k], n) == 0) {
        c_vault_leaked++;
        break;
      }
  }
  watch_free_fn(ctx, ptr, size, align);
}

static guatiao_alloc c_vault_alloc = {sizeof(guatiao_alloc), &c_vault_watch, watch_alloc_fn, vault_free_fn, NULL, 0};
static fx_value_string_fn c_vault_string = NULL;
static fx_value_map_fn c_vault_map = NULL;
static fx_map_set_fn c_vault_set = NULL;
static fx_alloc_wiping_fn c_vault_wiping = NULL;
static guatiao_alloc c_vault_wiping_buf;

typedef struct fx_vault_vtable {
  guatiao_kind_header header;
  guatiao_status (*read)(void *ctx, guatiao_str key, guatiao_value *out, guatiao_provider_error *err);
  guatiao_status (*every)(void *ctx, guatiao_map *out, guatiao_provider_error *err);
  guatiao_status (*pin)(void *ctx, guatiao_string *out);
  guatiao_status (*label)(void *ctx, guatiao_string *out);
  guatiao_status (*touch)(void *ctx, guatiao_map *map);
  guatiao_status (*keep)(void *ctx, guatiao_value *value);
} fx_vault_vtable;

/* Whether read and every answer and then refuse, the words built in the C provider's own allocator. */
static int fx_vault_refuse = 0;

static guatiao_status fx_vault_refusal(guatiao_provider_error *err) {
  guatiao_value m;
  memset(&m, 0, sizeof m);
  guatiao_str w = {(const uint8_t *)"c-refusal-words", 15};
  if (err && c_vault_string(&c_vault_alloc, w, &m) == GUATIAO_OK) {
    err->status = GUATIAO_ERR_NOT_FOUND;
    err->message = m.payload.text;
  }
  return GUATIAO_ERR_NOT_FOUND;
}

static guatiao_status fx_vault_read(void *ctx, guatiao_str key, guatiao_value *out, guatiao_provider_error *err) {
  int ignore_carrier = *(int *)ctx;
  const guatiao_alloc *a = (!ignore_carrier && out->payload.map.alloc) ? out->payload.map.alloc : &c_vault_alloc;
  guatiao_status st = c_vault_string(a, key, out);
  if (st == GUATIAO_OK && fx_vault_refuse) return fx_vault_refusal(err);
  return st;
}

static guatiao_status fx_vault_every(void *ctx, guatiao_map *out, guatiao_provider_error *err) {
  int ignore_carrier = *(int *)ctx;
  const guatiao_alloc *a = (!ignore_carrier && out->alloc) ? out->alloc : &c_vault_alloc;
  guatiao_value m, v;
  memset(&m, 0, sizeof m);
  memset(&v, 0, sizeof v);
  guatiao_status st = c_vault_map(a, &m);
  if (st) return st;
  guatiao_str k = {(const uint8_t *)"token", 5};
  guatiao_str val = {(const uint8_t *)"c-map-secret", 12};
  st = c_vault_string(a, val, &v);
  if (st) return st;
  st = c_vault_set(a, &m, k, &v);
  if (st) return st;
  *out = m.payload.map;
  if (fx_vault_refuse) return fx_vault_refusal(err);
  return GUATIAO_OK;
}

static guatiao_status fx_vault_pin(void *ctx, guatiao_string *out) {
  int ignore_carrier = *(int *)ctx;
  const guatiao_alloc *a = &c_vault_alloc;
  if (!ignore_carrier && c_vault_wiping && c_vault_wiping(&c_vault_wiping_buf) == GUATIAO_OK) a = &c_vault_wiping_buf;
  guatiao_value v;
  memset(&v, 0, sizeof v);
  guatiao_str s = {(const uint8_t *)"c-pin-777", 9};
  guatiao_status st = c_vault_string(a, s, &v);
  if (st) return st;
  *out = v.payload.text;
  return GUATIAO_OK;
}

static guatiao_status fx_vault_label(void *ctx, guatiao_string *out) {
  (void)ctx;
  guatiao_value v;
  memset(&v, 0, sizeof v);
  guatiao_str s = {(const uint8_t *)"c-keeper", 8};
  guatiao_status st = c_vault_string(&c_vault_alloc, s, &v);
  if (st) return st;
  *out = v.payload.text;
  return GUATIAO_OK;
}

static guatiao_status fx_vault_touch(void *ctx, guatiao_map *map) {
  (void)ctx;
  (void)map;
  return GUATIAO_OK;
}

static guatiao_status fx_vault_keep(void *ctx, guatiao_value *value) {
  (void)ctx;
  (void)value;
  return GUATIAO_OK;
}

static fx_vault_vtable fx_vault_table = {
    {sizeof(fx_vault_vtable), 0}, fx_vault_read, fx_vault_every, fx_vault_pin, fx_vault_label, fx_vault_touch,
    fx_vault_keep};
static int fx_vault_ctx_respect = 0;
static int fx_vault_ctx_ignore = 1;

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

static int fill(job *j, int nrhs, const mxArray *prhs[], int calls) {
  memset(j, 0, sizeof *j);
  if (nrhs < 6) return 0;
  j->table = (const greeter_vtable *)addr(prhs[2]);
  j->ctx = addr(prhs[3]);
  j->free_value = free_of(prhs[1]);
  if (!j->table || !j->free_value) return 0;
  mxGetString(prhs[4], j->name, sizeof j->name);
  mxGetString(prhs[5], j->expect, sizeof j->expect);
  j->calls = calls;
  return 1;
}

static mxArray *row(int n, const double *v) {
  mxArray *x = mxCreateDoubleMatrix(1, (mwSize)n, mxREAL);
  memcpy(mxGetData(x), v, sizeof(double) * (size_t)n);
  return x;
}

#define MAX_THREADS 16
static job detached;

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

static void free_err(value_free_fn free_value, guatiao_provider_error *err) {
  if (!err->message.cap) return;
  guatiao_value m;
  memset(&m, 0, sizeof m);
  m.tag = GUATIAO_STRING;
  m.payload.text = err->message;
  free_value(&m);
}

/* A listener of this file's: counts how many were destroyed. */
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

/* Each command answers into plhs[0]; a refusal sets `failure`, raised at
 * the gateway's top below. */
static int dispatch(const char *cmd, int nlhs, mxArray *plhs[], int nrhs, const mxArray *prhs[]) {
  (void)nlhs;
  if (!strcmp(cmd, "greet_here")) {
    /* greet_here(lib, table, ctx, name, expect, calls) -> [ok refused other last] */
    job j;
    if (nrhs < 7 || !fill(&j, nrhs, prhs, (int)mxGetScalar(prhs[6]))) return 0;
    call_greet(&j);
    double v[4] = {j.ok, j.refused, j.other, (double)j.last};
    plhs[0] = row(4, v);
    return 1;
  }
  if (!strcmp(cmd, "greet_threads")) {
    /* greet_threads(lib, table, ctx, name, expect, threads, calls) -> [ok refused other] */
    if (nrhs < 8) return 0;
    int n = (int)mxGetScalar(prhs[6]);
    if (n < 1 || n > MAX_THREADS) return 0;
    job jobs[MAX_THREADS];
    for (int i = 0; i < n; i++)
      if (!fill(&jobs[i], nrhs, prhs, (int)mxGetScalar(prhs[7]))) return 0;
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
    double v[3] = {0, 0, 0};
    for (int i = 0; i < n; i++) {
      v[0] += jobs[i].ok;
      v[1] += jobs[i].refused;
      v[2] += jobs[i].other;
    }
    plhs[0] = row(3, v);
    return 1;
  }
  if (!strcmp(cmd, "greet_detached")) {
    /* greet_detached(lib, table, ctx, name, expect): one thread left running */
    if (!fill(&detached, nrhs, prhs, 1)) return 0;
#ifdef _WIN32
    HANDLE t = CreateThread(NULL, 0, run, &detached, 0, NULL);
    if (!t) return 0;
    CloseHandle(t);
#else
    pthread_t t;
    if (pthread_create(&t, NULL, run, &detached)) return 0;
    pthread_detach(t);
#endif
    plhs[0] = mxCreateDoubleMatrix(0, 0, mxREAL);
    return 1;
  }
  if (!strcmp(cmd, "detached")) {
    /* detached() -> the status the detached thread's call answered, [] until done */
    plhs[0] = detached.done ? mxCreateDoubleScalar((double)detached.last) : mxCreateDoubleMatrix(0, 0, mxREAL);
    return 1;
  }
  if (!strcmp(cmd, "destroy_on_thread")) {
    /* destroy_on_thread(table, size, ctx) */
    if (nrhs < 4) return 0;
    destroy_job d;
    d.object.table = addr(prhs[1]);
    d.object.size = (size_t)mxGetScalar(prhs[2]);
    d.object.ctx = addr(prhs[3]);
    if (!d.object.table) return 0;
#ifdef _WIN32
    HANDLE t = CreateThread(NULL, 0, run_destroy, &d, 0, NULL);
    WaitForSingleObject(t, INFINITE);
    CloseHandle(t);
#else
    pthread_t t;
    pthread_create(&t, NULL, run_destroy, &d);
    pthread_join(t, NULL);
#endif
    plhs[0] = mxCreateDoubleMatrix(0, 0, mxREAL);
    return 1;
  }
  if (!strcmp(cmd, "greeter_caller")) {
    /* greeter_caller(caller path, host, key, name, out node) -> status */
    if (nrhs < 6) return 0;
    void *p = open_symbol(prhs[1], "greeter_caller_run");
    if (!p) {
      snprintf(failure, sizeof failure, "greeter_caller_run not found");
      return 0;
    }
    caller_fn run_caller;
    memcpy(&run_caller, &p, sizeof run_caller);
    char k[256], n[256];
    mxGetString(prhs[3], k, sizeof k);
    mxGetString(prhs[4], n, sizeof n);
    guatiao_status st = run_caller((const guatiao_host_info *)addr(prhs[2]), guatiao_str_from(k, strlen(k)),
                                   guatiao_str_from(n, strlen(n)), (guatiao_value *)addr(prhs[5]));
    plhs[0] = mxCreateDoubleScalar((double)st);
    return 1;
  }
  if (!strcmp(cmd, "wide_caller")) {
    /* wide_caller(caller path, host, key, out node) -> status */
    if (nrhs < 5) return 0;
    void *p = open_symbol(prhs[1], "greeter_caller_wide");
    if (!p) {
      snprintf(failure, sizeof failure, "greeter_caller_wide not found");
      return 0;
    }
    wide_caller_fn run_wide;
    memcpy(&run_wide, &p, sizeof run_wide);
    char k[256];
    mxGetString(prhs[3], k, sizeof k);
    guatiao_status st = run_wide((const guatiao_host_info *)addr(prhs[2]), guatiao_str_from(k, strlen(k)),
                                 (guatiao_value *)addr(prhs[4]));
    plhs[0] = mxCreateDoubleScalar((double)st);
    return 1;
  }
  if (!strcmp(cmd, "greet_into_alloc")) {
    /* greet_into_alloc(lib, table, ctx, name, alloc) -> [status, whether the
     * answer's map records that allocator]; the answer is freed */
    if (nrhs < 6) return 0;
    value_free_fn free_value = free_of(prhs[1]);
    const greeter_vtable *t = (const greeter_vtable *)addr(prhs[2]);
    const guatiao_alloc *a = (const guatiao_alloc *)addr(prhs[5]);
    if (!free_value || !t) return 0;
    char n[256];
    mxGetString(prhs[4], n, sizeof n);
    guatiao_map out;
    memset(&out, 0, sizeof out);
    out.alloc = a;
    guatiao_provider_error err;
    memset(&err, 0, sizeof err);
    guatiao_status st = t->greet(addr(prhs[3]), guatiao_str_from(n, strlen(n)), &out, &err);
    int same = st == GUATIAO_OK && out.alloc == a;
    if (st == GUATIAO_OK) {
      guatiao_value v;
      memset(&v, 0, sizeof v);
      v.tag = GUATIAO_MAP;
      v.payload.map = out;
      free_value(&v);
    }
    free_err(free_value, &err);
    double v[2] = {(double)st, same};
    plhs[0] = row(2, v);
    return 1;
  }
  if (!strcmp(cmd, "library_unload")) {
    /* library_unload(info) -> what the descriptor's own unload slot answers */
    const guatiao_library_info *i = nrhs > 1 ? (const guatiao_library_info *)addr(prhs[1]) : NULL;
    if (!i) return 0;
    plhs[0] = mxCreateDoubleScalar(i->unload ? (double)i->unload() : -1);
    return 1;
  }
  if (!strcmp(cmd, "create_null_out")) {
    /* create_null_out(lib, info, which, config node) -> a create slot's status given nowhere to write */
    if (nrhs < 5) return 0;
    value_free_fn free_value = free_of(prhs[1]);
    const guatiao_library_info *i = (const guatiao_library_info *)addr(prhs[2]);
    if (!free_value || !i) return 0;
    const guatiao_provider_info *p =
        (const guatiao_provider_info *)((const char *)i->providers.ptr + i->providers.stride * (size_t)mxGetScalar(prhs[3]));
    guatiao_provider_error err;
    memset(&err, 0, sizeof err);
    guatiao_status st = p->create(p->ctx, (const guatiao_value *)addr(prhs[4]), NULL, &err);
    free_err(free_value, &err);
    plhs[0] = mxCreateDoubleScalar((double)st);
    return 1;
  }
  if (!strcmp(cmd, "both")) {
    /* both(table, ctx, a, b) -> the status of a pair's both(a, b), both
     * handed over: the map at each node, left absent, or null for 0 */
    if (nrhs < 5 || !addr(prhs[1])) return 0;
    typedef guatiao_status (*both_fn)(void *ctx, guatiao_map *a, guatiao_map *b, int64_t *out);
    both_fn both;
    memcpy(&both, (const char *)addr(prhs[1]) + sizeof(guatiao_kind_header), sizeof both);
    guatiao_map m[2];
    guatiao_map *given[2] = {NULL, NULL};
    for (int i = 0; i < 2; i++) {
      guatiao_value *v = (guatiao_value *)addr(prhs[3 + i]);
      if (!v) continue;
      m[i] = v->payload.map;
      memset(v, 0, sizeof *v);
      given[i] = &m[i];
    }
    int64_t out = 0;
    plhs[0] = mxCreateDoubleScalar((double)both(addr(prhs[2]), given[0], given[1], &out));
    return 1;
  }
  if (!strcmp(cmd, "put_refused")) {
    /* put_refused(table, ctx) -> the status of a pocket's put(label, item):
     * a label that is not UTF-8, then a listener of this file's handed over */
    if (nrhs < 3 || !addr(prhs[1])) return 0;
    typedef guatiao_status (*put_fn)(void *ctx, guatiao_str label, guatiao_object item, guatiao_provider_error *err);
    put_fn put;
    memcpy(&put, (const char *)addr(prhs[1]) + sizeof(guatiao_kind_header), sizeof put);
    guatiao_object item = {&FX_LISTENER, sizeof FX_LISTENER, &listeners_destroyed};
    guatiao_provider_error err;
    memset(&err, 0, sizeof err);
    guatiao_str label = {(const uint8_t *)"\xff", 1};
    guatiao_status st = put(addr(prhs[2]), label, item, &err);
    if (err.message.cap) err.message.alloc->free(err.message.alloc->ctx, (void *)err.message.ptr, err.message.cap, 1);
    plhs[0] = mxCreateDoubleScalar((double)st);
    return 1;
  }
  if (!strcmp(cmd, "put_two")) {
    /* put_two(table, ctx) -> the status of a pocket2's put(label, a, b):
     * two listeners of this file's handed over */
    if (nrhs < 3 || !addr(prhs[1])) return 0;
    typedef guatiao_status (*put_fn)(void *ctx, guatiao_str label, guatiao_object a, guatiao_object b,
                                     guatiao_provider_error *err);
    put_fn put;
    memcpy(&put, (const char *)addr(prhs[1]) + sizeof(guatiao_kind_header), sizeof put);
    guatiao_object a = {&FX_LISTENER, sizeof FX_LISTENER, &listeners_destroyed};
    guatiao_object b = {&FX_LISTENER, sizeof FX_LISTENER, &listeners_destroyed};
    guatiao_provider_error err;
    memset(&err, 0, sizeof err);
    guatiao_str label = {(const uint8_t *)"x", 1};
    guatiao_status st = put(addr(prhs[2]), label, a, b, &err);
    if (err.message.cap) err.message.alloc->free(err.message.alloc->ctx, (void *)err.message.ptr, err.message.cap, 1);
    plhs[0] = mxCreateDoubleScalar((double)st);
    return 1;
  }
  if (!strcmp(cmd, "listeners_destroyed")) {
    /* listeners_destroyed() -> how many of this file's listeners were destroyed */
    plhs[0] = mxCreateDoubleScalar((double)listeners_destroyed);
    return 1;
  }
  if (!strcmp(cmd, "entry_answers")) {
    /* entry_answers(entry) -> whether the entry, called with no host, answers a descriptor */
    void *p = nrhs > 1 ? addr(prhs[1]) : NULL;
    if (!p) return 0;
    typedef const guatiao_library_info *(*entry_fn)(const guatiao_host_info *);
    entry_fn e;
    memcpy(&e, &p, sizeof e);
    plhs[0] = mxCreateLogicalScalar(e(NULL) != NULL);
    return 1;
  }
  if (!strcmp(cmd, "shelf")) {
    /* shelf(path, control, arg): the C shelf's shelf_take, shelf_put,
     * shelf_refuse or shelf_closed -> what shelf_closed answers, else [] */
    if (nrhs < 4) return 0;
    char control[32];
    mxGetString(prhs[2], control, sizeof control);
    void *p = open_symbol(prhs[1], control);
    if (!p) {
      snprintf(failure, sizeof failure, "no control %s", control);
      return 0;
    }
    int arg = (int)mxGetScalar(prhs[3]);
    if (!strcmp(control, "shelf_closed")) {
      int (*f)(int);
      memcpy(&f, &p, sizeof f);
      plhs[0] = mxCreateDoubleScalar((double)f(arg));
    } else if (!strcmp(control, "shelf_refuse")) {
      void (*f)(bool);
      memcpy(&f, &p, sizeof f);
      f(arg != 0);
      plhs[0] = mxCreateDoubleMatrix(0, 0, mxREAL);
    } else {
      void (*f)(int);
      memcpy(&f, &p, sizeof f);
      f(arg);
      plhs[0] = mxCreateDoubleMatrix(0, 0, mxREAL);
    }
    return 1;
  }
  if (!strcmp(cmd, "catalog_built")) {
    /* catalog_built(path) -> how many times any `create` of the catalog
     * library at `path` was called */
    void *p = nrhs > 1 ? open_symbol(prhs[1], "catalog_built") : NULL;
    if (!p) {
      snprintf(failure, sizeof failure, "no catalog_built");
      return 0;
    }
    int (*f)(void);
    memcpy(&f, &p, sizeof f);
    plhs[0] = mxCreateDoubleScalar((double)f());
    return 1;
  }
  if (!strcmp(cmd, "probe_wipe")) {
    /* probe_wipe(core_path, secret) -> whether guatiao_value_wipe overwrote
     * the secret bytes before calling free and alloc_is_wiping matches. */
    if (nrhs < 3 || !mxIsChar(prhs[2])) return 0;
    fx_alloc_wiping_fn alloc_wiping = NULL;
    fx_alloc_is_wiping_fn is_wiping = NULL;
    fx_value_string_fn value_string = NULL;
    fx_value_wipe_fn value_wipe = NULL;
    FX_SYM(prhs[1], "guatiao_alloc_wiping", alloc_wiping);
    FX_SYM(prhs[1], "guatiao_alloc_is_wiping", is_wiping);
    FX_SYM(prhs[1], "guatiao_value_string", value_string);
    FX_SYM(prhs[1], "guatiao_value_wipe", value_wipe);
    if (!alloc_wiping || !is_wiping || !value_string || !value_wipe) {
      snprintf(failure, sizeof failure, "missing core wipe symbols");
      return 0;
    }
    char buf[256];
    if (mxGetString(prhs[2], buf, sizeof buf)) return 0;
    watch_ctx w = {buf, strlen(buf), 0, 0, 0};
    guatiao_alloc wa = {sizeof(guatiao_alloc), &w, watch_alloc_fn, watch_free_fn, NULL, 0};
    guatiao_value v;
    memset(&v, 0, sizeof v);
    guatiao_str s = {(const uint8_t *)buf, w.needle_len};
    if (value_string(&wa, s, &v) != GUATIAO_OK) {
      snprintf(failure, sizeof failure, "guatiao_value_string failed");
      return 0;
    }
    if (value_wipe(&v) != GUATIAO_OK) {
      snprintf(failure, sizeof failure, "guatiao_value_wipe failed");
      return 0;
    }
    guatiao_alloc core_w;
    memset(&core_w, 0, sizeof core_w);
    guatiao_status wst = alloc_wiping(&core_w);
    int ok = wst == GUATIAO_OK && w.freed >= 1 && w.cleared == 1 && w.live == 0 && v.tag == GUATIAO_NULL &&
             is_wiping(&core_w) && !is_wiping(&wa);
    /* The same allocator claiming the bit is recognised; an unknown bit is refused. */
    guatiao_alloc claim = wa;
    claim.flags = GUATIAO_ALLOC_WIPES;
    ok = ok && is_wiping(&claim);
    claim.flags = 0x80000000u;
    ok = ok && !is_wiping(&claim);
    plhs[0] = mxCreateLogicalScalar(ok != 0);
    return 1;
  }
  if (!strcmp(cmd, "call_vault_m")) {
    /* call_vault_m(core_path, table, ctx, key, use_carrier) -> [read_is_sens, pin_is_sens] */
    if (nrhs < 6 || !addr(prhs[2]) || !addr(prhs[3]) || !mxIsChar(prhs[4])) return 0;
    fx_alloc_wiping_fn alloc_wiping = NULL;
    fx_value_is_sensitive_fn is_sens = NULL;
    value_free_fn vfree = free_of(prhs[1]);
    FX_SYM(prhs[1], "guatiao_alloc_wiping", alloc_wiping);
    FX_SYM(prhs[1], "guatiao_value_is_sensitive", is_sens);
    if (!alloc_wiping || !is_sens || !vfree) return 0;
    const fx_vault_vtable *vt = (const fx_vault_vtable *)addr(prhs[2]);
    void *ctx = addr(prhs[3]);
    char keybuf[128];
    if (mxGetString(prhs[4], keybuf, sizeof keybuf)) return 0;
    int use_carrier = (int)mxGetScalar(prhs[5]);

    guatiao_alloc core_w;
    memset(&core_w, 0, sizeof core_w);
    if (alloc_wiping(&core_w) != GUATIAO_OK) {
      snprintf(failure, sizeof failure, "guatiao_alloc_wiping failed");
      return 0;
    }

    guatiao_value out_val;
    memset(&out_val, 0, sizeof out_val);
    if (use_carrier) out_val.payload.map.alloc = &core_w;
    guatiao_provider_error err;
    memset(&err, 0, sizeof err);
    guatiao_str k = {(const uint8_t *)keybuf, strlen(keybuf)};
    guatiao_status st = vt->read(ctx, k, &out_val, &err);
    if (err.message.cap && err.message.alloc && err.message.alloc->free)
      err.message.alloc->free(err.message.alloc->ctx, (void *)err.message.ptr, err.message.cap, 1);
    if (st != GUATIAO_OK) {
      vfree(&out_val);
      snprintf(failure, sizeof failure, "vault read failed (%u)", (unsigned)st);
      return 0;
    }
    int r_sens = is_sens(&out_val) ? 1 : 0;
    vfree(&out_val);

    guatiao_string out_pin;
    memset(&out_pin, 0, sizeof out_pin);
    st = vt->pin(ctx, &out_pin);
    if (st != GUATIAO_OK) {
      snprintf(failure, sizeof failure, "vault pin failed (%u)", (unsigned)st);
      return 0;
    }
    guatiao_value pv;
    memset(&pv, 0, sizeof pv);
    pv.tag = GUATIAO_STRING;
    pv.payload.text = out_pin;
    int p_sens = is_sens(&pv) ? 1 : 0;
    vfree(&pv);

    mxArray *res = mxCreateLogicalMatrix(1, 2);
    mxLogical *lp = mxGetLogicals(res);
    lp[0] = r_sens != 0;
    lp[1] = p_sens != 0;
    plhs[0] = res;
    return 1;
  }
  if (!strcmp(cmd, "vault_c_table")) {
    /* vault_c_table(core_path, floor_hash, ignore_carrier) -> [table, size, ctx] */
    if (nrhs < 4) return 0;
    FX_SYM(prhs[1], "guatiao_value_string", c_vault_string);
    FX_SYM(prhs[1], "guatiao_value_map", c_vault_map);
    FX_SYM(prhs[1], "guatiao_map_set", c_vault_set);
    FX_SYM(prhs[1], "guatiao_alloc_wiping", c_vault_wiping);
    if (!c_vault_string || !c_vault_map || !c_vault_set || !c_vault_wiping) return 0;
    fx_vault_table.header.floor_hash = (uint32_t)mxGetScalar(prhs[2]);
    int ignore_carrier = (int)mxGetScalar(prhs[3]);
    c_vault_watch.live = 0;
    c_vault_watch.freed = 0;
    c_vault_leaked = 0;
    fx_vault_refuse = 0;
    plhs[0] = mxCreateNumericMatrix(1, 1, mxUINT64_CLASS, mxREAL);
    *(uint64_t *)mxGetData(plhs[0]) = (uint64_t)(uintptr_t)&fx_vault_table;
    if (nlhs > 1) plhs[1] = mxCreateDoubleScalar((double)sizeof(fx_vault_table));
    if (nlhs > 2) {
      plhs[2] = mxCreateNumericMatrix(1, 1, mxUINT64_CLASS, mxREAL);
      *(uint64_t *)mxGetData(plhs[2]) = (uint64_t)(uintptr_t)(ignore_carrier ? &fx_vault_ctx_ignore : &fx_vault_ctx_respect);
    }
    return 1;
  }
  if (!strcmp(cmd, "vault_c_refuse")) {
    /* vault_c_refuse(on): the C vault's read and every answer, then refuse with words of its own */
    fx_vault_refuse = nrhs > 1 ? (int)mxGetScalar(prhs[1]) : 0;
    return 1;
  }
  if (!strcmp(cmd, "call_vault_refused")) {
    /* call_vault_refused(core_path, table, ctx, key) -> [status, message in the wiping allocator, words kept] */
    if (nrhs < 5 || !addr(prhs[2]) || !addr(prhs[3]) || !mxIsChar(prhs[4])) return 0;
    fx_alloc_is_wiping_fn is_wiping = NULL;
    value_free_fn vfree = free_of(prhs[1]);
    FX_SYM(prhs[1], "guatiao_alloc_is_wiping", is_wiping);
    if (!is_wiping || !vfree) return 0;
    const fx_vault_vtable *vt = (const fx_vault_vtable *)addr(prhs[2]);
    char keybuf[128];
    if (mxGetString(prhs[4], keybuf, sizeof keybuf)) return 0;
    guatiao_value out_val;
    memset(&out_val, 0, sizeof out_val);
    guatiao_provider_error err;
    memset(&err, 0, sizeof err);
    guatiao_str k = {(const uint8_t *)keybuf, strlen(keybuf)};
    guatiao_status st = vt->read(addr(prhs[3]), k, &out_val, &err);
    mxArray *res = mxCreateDoubleMatrix(1, 3, mxREAL);
    mxGetPr(res)[0] = (double)st;
    mxGetPr(res)[1] = err.message.cap && err.message.alloc && is_wiping(err.message.alloc) ? 1 : 0;
    mxGetPr(res)[2] = err.message.len ? 1 : 0;
    if (err.message.cap && err.message.alloc && err.message.alloc->free)
      err.message.alloc->free(err.message.alloc->ctx, (void *)err.message.ptr, err.message.cap, 1);
    vfree(&out_val);
    plhs[0] = res;
    return 1;
  }
  if (!strcmp(cmd, "vault_c_wiped")) {
    /* vault_c_wiped() -> [blocks freed, of them still holding a secret] */
    mxArray *r = mxCreateDoubleMatrix(1, 2, mxREAL);
    mxGetPr(r)[0] = (double)c_vault_watch.freed;
    mxGetPr(r)[1] = (double)c_vault_leaked;
    plhs[0] = r;
    return 1;
  }
  if (!strcmp(cmd, "vault_c_live")) {
    plhs[0] = mxCreateDoubleScalar((double)c_vault_watch.live);
    return 1;
  }
  snprintf(failure, sizeof failure, "no command %s", cmd);
  return 0;
}

void mexFunction(int nlhs, mxArray *plhs[], int nrhs, const mxArray *prhs[]) {
  char cmd[64];
  if (nrhs < 1 || !mxIsChar(prhs[0]) || mxGetString(prhs[0], cmd, sizeof cmd))
    mexErrMsgIdAndTxt("gtfixture:usage", "gtfixture(command, ...)");
  failure[0] = '\0';
  if (!dispatch(cmd, nlhs, plhs, nrhs, prhs))
    mexErrMsgIdAndTxt("gtfixture:refused", "%s", failure[0] ? failure : "bad arguments");
}
