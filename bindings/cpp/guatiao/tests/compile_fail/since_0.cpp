// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Must not compile: a since of 0, which no generation is.

#include <guatiao/guatiao.hpp>

typedef struct zero_vtable {
  guatiao_kind_header header;
  guatiao_status (*a)(void *ctx, int64_t *out);
  guatiao_status (*b)(void *ctx, int64_t *out);
} zero_vtable;
#define zero_vtable_FLOOR_HASH 1u

GUATIAO_KIND(zero, zero_vtable,
             (required, a, std::int64_t()),
             (optional_since_0, b, std::int64_t()));
