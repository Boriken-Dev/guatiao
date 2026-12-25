// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The shelf kinds in C++ as they were born, over the tables the born
// shelf_kind.h declares.

#ifndef SHELF_KIND_HPP
#define SHELF_KIND_HPP

#include <shelf_kind.h>
#include <guatiao/guatiao.hpp>

namespace shelf_kind {

/// Where a shelf puts what it packs: implemented by the host and handed
/// over, the library owning it from the call on.
GUATIAO_OBJECT_KIND(basket, basket_vtable,
                    (required, put, void(std::string_view)));

/// A shelf of items.
GUATIAO_KIND(shelf, shelf_vtable,
             (required, count, std::uint64_t()),
             (required, pack, std::uint64_t(guatiao::object<basket>)));

}  // namespace shelf_kind

#endif  // SHELF_KIND_HPP
