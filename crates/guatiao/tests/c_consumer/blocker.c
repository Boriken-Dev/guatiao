/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * A library in C for the system C library, built by the foreign loader's
 * tests: one job that holds its worker until the test lets it go, and one
 * that answers at once.
 */

#include <stdint.h>
#include <sys/syscall.h>
#include <unistd.h>

struct gate {
    int32_t started;
    int32_t release;
    int64_t tid;
};

/* Reports that it runs, then holds the worker until `release` is set. */
void fixture_block(void *argument) {
    struct gate *g = argument;
    g->tid = (int64_t)syscall(SYS_gettid);
    __atomic_store_n(&g->started, 1, __ATOMIC_RELEASE);
    while (!__atomic_load_n(&g->release, __ATOMIC_ACQUIRE))
        usleep(1000);
}

/* Records the worker it ran on. */
void fixture_quick(void *argument) {
    struct gate *g = argument;
    g->tid = (int64_t)syscall(SYS_gettid);
}
