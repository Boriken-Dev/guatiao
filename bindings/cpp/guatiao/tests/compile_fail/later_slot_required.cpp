// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Must not compile: a slot added after the kind was born, marked required.

#include <guatiao/guatiao.hpp>

typedef struct late_vtable {
  guatiao_kind_header header;
  void (*destroy)(void *ctx);
  guatiao_status (*a)(void *ctx, int64_t *out);
  uintptr_t late_generation_1;
  guatiao_status (*b)(void *ctx, int64_t *out);
} late_vtable;
#define late_vtable_FLOOR_HASH 1u

GUATIAO_OBJECT_KIND(late, late_vtable,
                    (required, a, std::int64_t()),
                    (generation, late_generation_1, 2u),
                    (required_since_1, b, std::int64_t()));
