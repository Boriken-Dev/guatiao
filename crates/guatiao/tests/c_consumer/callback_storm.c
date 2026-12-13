/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * A library in C for the system C library, built by tests/foreign.rs: its
 * job starts threads of its own, each of which calls a slot of an object
 * the host handed over, so every call reaches the host from a thread the
 * host never saw.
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

struct storm {
    const struct nap_table *table;
    void *ctx;
    int64_t threads;
    int64_t answered;
    int64_t failed;
};

static void *one(void *argument) {
    struct storm *s = argument;
    int64_t out = 0;
    if (s->table->nap(s->ctx, &out) == 0 && out == 1)
        __atomic_add_fetch(&s->answered, 1, __ATOMIC_SEQ_CST);
    else
        __atomic_add_fetch(&s->failed, 1, __ATOMIC_SEQ_CST);
    return 0;
}

/* Starts `threads` threads at once, each calling the slot, and joins them;
 * a thread that could not be started counts as failed. */
void fixture_storm(void *argument) {
    struct storm *s = argument;
    pthread_t ids[1024];
    int64_t n = s->threads < 1024 ? s->threads : 1024;
    int64_t started = 0;
    for (int64_t i = 0; i < n; i++) {
        if (pthread_create(&ids[started], 0, one, s) == 0)
            started++;
        else
            __atomic_add_fetch(&s->failed, 1, __ATOMIC_SEQ_CST);
    }
    for (int64_t i = 0; i < started; i++)
        pthread_join(ids[i], 0);
}
