// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The keeper kind (examples/keeper_library/keeper.kinds.json): `keep`
// borrows a value, `keep_if` a value that may be none.

#ifndef GT_TEST_KEEPER_KIND_HPP
#define GT_TEST_KEEPER_KIND_HPP

#include <guatiao/guatiao.hpp>

extern "C" {
typedef struct keeper_vtable {
  guatiao_kind_header header;
  guatiao_status (*keep)(void* ctx, const guatiao_value* value, guatiao_string* out, guatiao_provider_error* err);
  guatiao_status (*keep_if)(void* ctx, const guatiao_value* value, guatiao_string* out, guatiao_provider_error* err);
} keeper_vtable;
}
#define keeper_vtable_FLOOR_HASH 2387063185u

GUATIAO_KIND(keeper, keeper_vtable,
             (required, keep, std::string(guatiao::view)),
             (required, keep_if, std::string(guatiao::nullable_view)));

#endif
