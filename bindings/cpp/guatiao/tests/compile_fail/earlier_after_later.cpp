// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Must not compile: a slot the kind was born with, after a later
// generation's word.

#include <guatiao/guatiao.hpp>

typedef struct back_vtable {
  guatiao_kind_header header;
  guatiao_status (*a)(void *ctx, int64_t *out);
  uintptr_t back_generation_1;
  guatiao_status (*b)(void *ctx, int64_t *out);
  guatiao_status (*c)(void *ctx, int64_t *out);
} back_vtable;
#define back_vtable_FLOOR_HASH 1u

GUATIAO_KIND(back, back_vtable,
             (required, a, std::int64_t()),
             (generation, back_generation_1, 2u),
             (optional_since_1, b, std::int64_t()),
             (optional, c, std::int64_t()));
