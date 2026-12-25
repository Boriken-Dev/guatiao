// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Must not compile: a generation's word that no slot follows.

#include <guatiao/guatiao.hpp>

typedef struct bare_vtable {
  guatiao_kind_header header;
  guatiao_status (*a)(void *ctx, int64_t *out);
  uintptr_t bare_generation_1;
} bare_vtable;
#define bare_vtable_FLOOR_HASH 1u

GUATIAO_KIND(bare, bare_vtable,
             (required, a, std::int64_t()),
             (generation, bare_generation_1, 2u));
