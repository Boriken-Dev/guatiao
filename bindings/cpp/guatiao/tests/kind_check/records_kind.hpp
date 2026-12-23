// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Must be refused against records.kinds.json: `run` lends records and
// `converter` opens a `run`, which only Rust and C carry; `plain` agrees.

GUATIAO_OBJECT_KIND(run, run_vtable,
                    (required, pull, std::uint64_t(guatiao::bytes_mut)));
GUATIAO_KIND(converter, converter_vtable,
             (required, open, guatiao::object<run>()));
GUATIAO_KIND(plain, plain_vtable,
             (required, n, std::uint32_t()));
