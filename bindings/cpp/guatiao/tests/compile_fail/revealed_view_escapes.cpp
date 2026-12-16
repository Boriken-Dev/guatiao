// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Must not compile: a view into the span cannot be returned out of its
// callback either.

#include <guatiao/guatiao.hpp>

int main() {
  guatiao::value v = guatiao::make(guatiao::item("secret"), guatiao::wiping_alloc());
  auto text = v.reveal([](const guatiao::revealed& r) { return r.string_view(); });
  (void)text;
  return 0;
}
