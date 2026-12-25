// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Must not compile: a slot saying generation 2 where the table has one
// generation after the first.

#include <guatiao/guatiao.hpp>

typedef struct gap_vtable {
  guatiao_kind_header header;
  guatiao_status (*a)(void *ctx, int64_t *out);
  uintptr_t gap_generation_1;
  guatiao_status (*b)(void *ctx, int64_t *out);
} gap_vtable;
#define gap_vtable_FLOOR_HASH 1u

GUATIAO_KIND(gap, gap_vtable,
             (required, a, std::int64_t()),
             (generation, gap_generation_1, 2u),
             (optional_since_2, b, std::int64_t()));
