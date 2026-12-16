// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Must not compile: a revealed span is scoped and cannot be copied.

#include <guatiao/guatiao.hpp>

int main() {
  guatiao::value v = guatiao::make(guatiao::item("secret"), guatiao::wiping_alloc());
  auto r = v.reveal();
  auto copy = r;
  (void)copy;
  return 0;
}
