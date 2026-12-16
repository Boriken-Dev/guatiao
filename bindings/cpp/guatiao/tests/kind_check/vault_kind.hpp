// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

#ifndef GT_TEST_VAULT_KIND_HPP
#define GT_TEST_VAULT_KIND_HPP

#include <guatiao/guatiao.hpp>

extern "C" {
typedef struct vault_vtable {
  guatiao_kind_header header;
  guatiao_status (*read)(void* ctx, guatiao_str key, guatiao_value* out, guatiao_provider_error* err);
  guatiao_status (*every)(void* ctx, guatiao_map* out, guatiao_provider_error* err);
  guatiao_status (*pin)(void* ctx, guatiao_string* out);
  guatiao_status (*hint)(void* ctx, guatiao_string* out);
  guatiao_status (*label)(void* ctx, guatiao_string* out);
  guatiao_status (*touch)(void* ctx, guatiao_map* map);
  guatiao_status (*keep)(void* ctx, guatiao_value* value);
} vault_vtable;

typedef struct token_box_vtable {
  guatiao_kind_header header;
  void (*destroy)(void* ctx);
  guatiao_status (*secret)(void* ctx, guatiao_string* out);
} token_box_vtable;
}
#define vault_vtable_FLOOR_HASH 1835814789u
#define token_box_vtable_FLOOR_HASH 123456789u

namespace gt_vault {

GUATIAO_KIND(vault, vault_vtable,
             (required_sensitive, read, guatiao::value(std::string_view)),
             (required_sensitive, every, guatiao::map()),
             (required_sensitive, pin, std::string()),
             (optional_sensitive, hint, std::string()),
             (required, label, std::string()),
             (required, touch, void(guatiao::map_ref)),
             (required, keep, void(guatiao::value)));

GUATIAO_OBJECT_KIND(token_box, token_box_vtable,
                    (required_sensitive, secret, std::string()));

}  // namespace gt_vault

#endif  // GT_TEST_VAULT_KIND_HPP
