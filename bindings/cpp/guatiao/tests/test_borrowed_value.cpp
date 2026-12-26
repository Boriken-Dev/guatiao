// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Nothing given for a value a slot borrows: an empty `view` is a null
// value, and an empty `nullable_view` no value at all. Registered in this
// process and called through its table as any host calls it.

#include "support/guatiao_counting_default.hpp"  // first: it names the default allocator

#include "kind_check/keeper_kind.hpp"
#include "support/harness.hpp"

namespace {

using gt_test::counted;

std::string says(guatiao::view value) {
  if (value.is_null()) return "null";
  if (value.is_absent()) return "absent";
  return "number " + std::to_string(value.int_or(0));
}

struct keeps {
  std::string keep(guatiao::view value) { return says(value); }
  std::string keep_if(guatiao::nullable_view value) { return value ? says(*value) : "nothing"; }
};

guatiao::library cpp_keeper() {
  guatiao::library lib("cpp_keeper", "1.0.0");
  lib.single<keeps, keeper>("keeps");
  return lib;
}

}  // namespace

int main() {
  {
    guatiao::registry reg = MUST(guatiao::registry::try_open("cpp-borrowed-value", "0.1", counted().get()));
    guatiao::value loaded = MUST(reg.try_register_library<&cpp_keeper>("cpp_keeper"));
    CHECK(loaded.contains("loaded"));
    auto k = MUST(keeper::try_bind(reg, "cpp_keeper_keeps"));
    guatiao::value three = MUST(guatiao::try_make(guatiao::item(3)));
    guatiao::value null = guatiao::value::null();
    CHECK(MUST(k.try_keep(guatiao::view())) == "null");
    CHECK(MUST(k.try_keep(three)) == "number 3");
    CHECK(MUST(k.try_keep_if(guatiao::nullable_view())) == "nothing");
    CHECK(MUST(k.try_keep_if(nullptr)) == "nothing");
    CHECK(MUST(k.try_keep_if(null)) == "null");
    CHECK(MUST(k.try_keep_if(three)) == "number 3");

    // A null pointer where the slot is not nullable is refused, as a
    // caller that takes the slot for a nullable one would send it.
    const auto* table = static_cast<const keeper_vtable*>(k.table());
    guatiao_string out{};
    guatiao_provider_error err{};
    CHECK(table->keep(k.ctx(), nullptr, &out, &err) == GUATIAO_ERR_NULL);
    guatiao::detail::release_string(err.message);
  }
  CHECK_MSG(counted().live() == 0, std::to_string(counted().live()) + " blocks left");
  return gt_test::finish("borrowed value");
}
