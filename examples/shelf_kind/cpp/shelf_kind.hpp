// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The shelf kinds in C++ after each grew a generation, over the tables
// shelf_kind.h declares: each generation's word as the header names it,
// then the slots it added, marked with the generation they came in.

#ifndef SHELF_KIND_HPP
#define SHELF_KIND_HPP

#include <shelf_kind.h>
#include <guatiao/guatiao.hpp>

namespace shelf_kind {

/// Where a shelf puts what it packs: implemented by the host and handed
/// over, the library owning it from the call on.
GUATIAO_OBJECT_KIND(basket, basket_vtable,
                    (required, put, void(std::string_view)),
                    (generation, basket_generation_1, BASKET_GENERATION_1),
                    (optional_since_1, put_many, void(std::string_view, std::uint64_t)));

/// A shelf of items.
GUATIAO_KIND(shelf, shelf_vtable,
             (required, count, std::uint64_t()),
             (required, pack, std::uint64_t(guatiao::object<basket>)),
             (generation, shelf_generation_1, SHELF_GENERATION_1),
             (optional_since_1, capacity, std::uint64_t()));

}  // namespace shelf_kind

#endif  // SHELF_KIND_HPP
