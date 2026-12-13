/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * A library in C for the system C library, built by tests/foreign.rs: its
 * jobs start threads of their own, each of which calls a slot of an object
 * the host handed over, so every call reaches the host from a thread the
 * host never saw. In `fixture_climb` the host calls back into the library
 * (`fixture_bounce`), which calls the host again from the same thread.
 */

#include <pthread.h>
#include <stdint.h>

/* An object kind's table with one `&self` slot after `destroy`. */
struct nap_table {
    uint32_t struct_size;
    uint32_t floor_hash;
    void (*destroy)(void *ctx);
    uint32_t (*nap)(void *ctx, int64_t *out);
};

/* The same, its slot taking the depth of the call. */
struct hop_table {
    uint32_t struct_size;
    uint32_t floor_hash;
    void (*destroy)(void *ctx);
    uint32_t (*hop)(void *ctx, int64_t level, int64_t *out);
};

struct storm {
    const void *table;
    void *ctx;
    int64_t threads;
    int64_t answered;
    int64_t failed;
};

static void count(struct storm *s, int ok) {
    __atomic_add_fetch(ok ? &s->answered : &s->failed, 1, __ATOMIC_SEQ_CST);
}

static void *nap_once(void *argument) {
    struct storm *s = argument;
    const struct nap_table *t = s->table;
    int64_t out = 0;
    count(s, t->nap(s->ctx, &out) == 0 && out == 1);
    return 0;
}

static void *climb_once(void *argument) {
    struct storm *s = argument;
    const struct hop_table *t = s->table;
    int64_t out = 0;
    count(s, t->hop(s->ctx, 1, &out) == 0 && out == 2);
    return 0;
}

/* Starts `threads` threads at once running `body`, and joins them; a thread
 * that could not be started counts as failed. */
static void storm_with(struct storm *s, void *(*body)(void *)) {
    pthread_t ids[1024];
    int64_t n = s->threads < 1024 ? s->threads : 1024;
    int64_t started = 0;
    for (int64_t i = 0; i < n; i++) {
        if (pthread_create(&ids[started], 0, body, s) == 0)
            started++;
        else
            count(s, 0);
    }
    for (int64_t i = 0; i < started; i++)
        pthread_join(ids[i], 0);
}

/* Each thread calls `nap` once. */
void fixture_storm(void *argument) {
    storm_with(argument, nap_once);
}

/* Each thread calls `hop(1)`, which the host answers by calling
 * `fixture_bounce`, which calls `hop(2)` on the same thread. */
void fixture_climb(void *argument) {
    storm_with(argument, climb_once);
}

/* What `hop(2)` answered, or -1 when it failed. */
int64_t fixture_bounce(struct storm *s) {
    const struct hop_table *t = s->table;
    int64_t out = 0;
    return t->hop(s->ctx, 2, &out) == 0 ? out : -1;
}
