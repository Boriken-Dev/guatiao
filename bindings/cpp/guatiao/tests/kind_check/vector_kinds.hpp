// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The kinds that grew in the shared vectors
// (crates/guatiao-derive/tests/vectors/floor_hash.json, `generations`), as
// C++ declares them: checked against a description written from the
// vectors by generation_vectors.cmake, never compiled.

GUATIAO_KIND(pages, pages_vtable,
             (required, page, guatiao::value(std::uint64_t)),
             (optional, name, std::string()),
             (generation, pages_generation_1, PAGES_GENERATION_1),
             (optional_since_1, prefetch, void(guatiao::map_view)),
             (optional_since_1, fresh_page, guatiao::value(std::uint64_t)),
             (generation, pages_generation_2, PAGES_GENERATION_2),
             (optional_since_2, forget, std::uint32_t(std::uint64_t)));

GUATIAO_OBJECT_KIND(sink, sink_vtable,
                    (required, put, void(std::string_view)),
                    (generation, sink_generation_1, SINK_GENERATION_1),
                    (optional_since_1, flush, std::uint64_t()));
