// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Must not compile: a span is only ever made by the binding.

#include <guatiao/guatiao.hpp>

int main() {
  guatiao::revealed made(nullptr, 0);
  (void)made;
  return 0;
}
