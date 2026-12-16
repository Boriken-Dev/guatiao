// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Must not compile: revealing a temporary value would dangle when the
// expression ends.

#include <guatiao/guatiao.hpp>

int main() {
  auto r = guatiao::make(guatiao::item("secret"), guatiao::wiping_alloc()).reveal();
  (void)r;
  return 0;
}
