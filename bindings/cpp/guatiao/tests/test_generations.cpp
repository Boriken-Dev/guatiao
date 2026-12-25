// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A kind that grew, from C++: built twice, against the shelf kinds after
// they grew (GT_GROWN 1) and as they were born (GT_GROWN 0). Each build is
// a host over the Rust shelf libraries of both generations, serves a shelf
// of its own that Rust's `shelf_caller` reads at both, and, grown, reads
// hand-built tables under every rule of a table that grew and checks the
// shared vectors' hashes and refusals against the library.

#include "shelf_kind.hpp"

#include <cstring>
#include <string>
#include <vector>

#if defined(_WIN32)
#include <windows.h>
#else
#include <dlfcn.h>
#endif

#include "support/harness.hpp"
#include "support/json.hpp"

namespace {

namespace sk = shelf_kind;

const char* const items[] = {"apple", "pear", "fig"};

std::string library_file(const char* crate) {
  return std::string(SHELF_DIR) + "/" + GUATIAO_SHARED_PREFIX + crate + GUATIAO_SHARED_SUFFIX;
}

std::vector<std::string> strings_of(guatiao::view list) {
  std::vector<std::string> out;
  for (std::size_t i = 0; i < list.size(); ++i) out.emplace_back(list[i].string_or("?"));
  return out;
}

std::vector<std::string> twice_each() {
  std::vector<std::string> out;
  for (const char* i : items) {
    out.emplace_back(i);
    out.emplace_back(i);
  }
  return out;
}

std::vector<std::string> many_each() {
  std::vector<std::string> out;
  for (const char* i : items) out.emplace_back(std::string(i) + "*2");
  return out;
}

// ---- the basket a host hands over ---------------------------------------------

/// Records what it was told.
struct recording {
  explicit recording(std::vector<std::string>* t) noexcept : told(t) {}
  std::vector<std::string>* told;
  void put(std::string_view item) { told->emplace_back(item); }
};
#if GT_GROWN
struct recording_many {
  explicit recording_many(std::vector<std::string>* t) noexcept : told(t) {}
  std::vector<std::string>* told;
  void put(std::string_view item) { told->emplace_back(item); }
  void put_many(std::string_view item, std::uint64_t times) {
    told->emplace_back(std::string(item) + "*" + std::to_string(times));
  }
};
#endif

// ---- a shelf of this side's, read by Rust ----------------------------------------

/// What each shelf's `pack` found of the basket it was handed: how many
/// generations it declares, and whether it offers `put_many`.
std::vector<std::pair<std::size_t, bool>>& seen() {
  static std::vector<std::pair<std::size_t, bool>> s;
  return s;
}

struct pantry {
  std::uint64_t count() { return 3; }
  guatiao::result<std::uint64_t> pack(guatiao::object<sk::basket> basket) {
#if GT_GROWN
    const bool many = basket.has_put_many();
#else
    const bool many = false;
#endif
    seen().emplace_back(basket.generations(), many);
    for (const char* item : items) {
#if GT_GROWN
      if (many) {
        auto put = basket.try_put_many(item, 2);
        if (!put) return put.error();
        continue;
      }
#endif
      for (int i = 0; i < 2; ++i) {
        auto put = basket.try_put(item);
        if (!put) return put.error();
      }
    }
    return std::uint64_t{6};
  }
};
#if GT_GROWN
struct capped_pantry : pantry {
  std::uint64_t capacity() { return 12; }
};
#endif

guatiao::library cpp_shelves() {
  guatiao::library lib("cpp_shelves", "1.0.0");
#if GT_GROWN
  lib.single<capped_pantry, sk::shelf>("capped");
#endif
  lib.single<pantry, sk::shelf>("pantry");
  return lib;
}

/// One of `shelf_caller`'s functions: Rust reading a shelf through a host block.
using caller_fn = guatiao_status (*)(const guatiao_host_info*, guatiao_str, guatiao_value*);

caller_fn caller(const char* name) {
  const std::string file = library_file("shelf_caller");
#if defined(_WIN32)
  HMODULE lib = LoadLibraryA(file.c_str());
  return lib ? reinterpret_cast<caller_fn>(reinterpret_cast<void*>(GetProcAddress(lib, name))) : nullptr;
#else
  void* lib = dlopen(file.c_str(), RTLD_NOW);
  return lib ? reinterpret_cast<caller_fn>(dlsym(lib, name)) : nullptr;
#endif
}

struct report {
  std::int64_t generations = -1, count = -1, packed = -1, capacity = -1;
  std::vector<std::string> told;
};

report rust_reads(const guatiao::registry& reg, std::string_view key, const char* function) {
  report r;
  caller_fn run = caller(function);
  if (!CHECK_MSG(run != nullptr, std::string("shelf_caller's ") + function + " is found")) return r;
  guatiao_value out{};
  guatiao_status s = run(reg.host(), guatiao_str{reinterpret_cast<const std::uint8_t*>(key.data()), key.size()}, &out);
  if (!CHECK_MSG(s == GUATIAO_OK, std::string(function) + " answered " + std::to_string(s))) return r;
  guatiao::value v = guatiao::value::adopt(out);
  r.generations = v["generations"].int_or(-1);
  r.count = v["count"].int_or(-1);
  r.packed = v["packed"].int_or(-1);
  r.capacity = v["capacity"].is_null() ? -2 : v["capacity"].int_or(-1);
  r.told = strings_of(v["told"]);
  return r;
}

void rust_reads_this_sides_shelf() {
  guatiao::registry reg = MUST(guatiao::registry::try_open("cpp-generations", "0.1"));
  MUST(reg.try_register_library<&cpp_shelves>("cpp_shelves"));
  seen().clear();
#if GT_GROWN
  report r = rust_reads(reg, "cpp_shelves_capped", "shelf_caller_run");
  CHECK(r.generations == 2 && r.count == 3 && r.packed == 6 && r.capacity == 12);
  CHECK(r.told == many_each());
  r = rust_reads(reg, "cpp_shelves_pantry", "shelf_caller_run");
  CHECK_MSG(r.generations == 2 && r.capacity == -2, "a slot left null says no");
  r = rust_reads(reg, "cpp_shelves_capped", "shelf_caller_run_born");
  CHECK(r.generations == 1 && r.count == 3 && r.packed == 6 && r.capacity == -2);
  CHECK_MSG(r.told == twice_each(), "a basket built before `put_many` is asked, and says no");
  // The basket Rust's grown caller hands over offers `put_many`; the
  // born caller's declares generation 0 alone.
  CHECK(seen() == (std::vector<std::pair<std::size_t, bool>>{{2, true}, {2, true}, {1, false}}));
#else
  for (const char* function : {"shelf_caller_run", "shelf_caller_run_born"}) {
    report r = rust_reads(reg, "cpp_shelves_pantry", function);
    CHECK(r.generations == 1 && r.count == 3 && r.packed == 6 && r.capacity == -2);
    CHECK(r.told == twice_each());
  }
  CHECK(seen() == (std::vector<std::pair<std::size_t, bool>>{{1, false}, {1, false}}));
#endif
}

// ---- this side as a host over Rust's shelves ------------------------------------

void a_host_over_both_libraries() {
  guatiao::registry reg = MUST(guatiao::registry::try_open("cpp-generations", "0.1"));
  MUST(reg.try_load_file(library_file("shelf_library")));
  MUST(reg.try_load_file(library_file("shelf_library_born")));
  auto grown = MUST(sk::shelf::try_bind(reg, "shelf_library_pantry"));
  auto born = MUST(sk::shelf::try_bind(reg, "shelf_library_born_pantry"));
  CHECK(MUST(grown.try_count()) == 3 && MUST(born.try_count()) == 3);
#if GT_GROWN
  CHECK(grown.generations() == 2 && grown.has_capacity() && MUST(grown.try_capacity()) == 12);
  CHECK(born.generations() == 1 && !born.has_capacity());
  auto absent = born.try_capacity();
  CHECK(absent.code() == guatiao::status::unsupported && absent.error().message() == "the table has no capacity");

  std::vector<std::string> told;
  CHECK(MUST(grown.try_pack(guatiao::object<sk::basket>::make<recording_many>(&told))) == 6);
  CHECK(told == many_each());
  told.clear();
  CHECK(MUST(born.try_pack(guatiao::object<sk::basket>::make<recording_many>(&told))) == 6);
  CHECK_MSG(told == twice_each(), "the older library knows `put` alone");
  told.clear();
  // A basket of the grown kind with no `put_many`: generation 1 offered,
  // its slot null, and the library's default body puts one at a time.
  CHECK(MUST(grown.try_pack(guatiao::object<sk::basket>::make<recording>(&told))) == 6);
  CHECK(told == twice_each());
#else
  CHECK(grown.generations() == 1 && born.generations() == 1);
  for (auto* shelf : {&grown, &born}) {
    std::vector<std::string> told;
    CHECK(MUST(shelf->try_pack(guatiao::object<sk::basket>::make<recording>(&told))) == 6);
    CHECK_MSG(told == twice_each(), "a library after the kind grew runs `put_many`'s default body");
  }
#endif
}

#if GT_GROWN
// ---- tables read under every rule --------------------------------------------------

constexpr std::size_t word = sizeof(std::uintptr_t);
constexpr std::size_t floor_size = offsetof(shelf_vtable, shelf_generation_1);
constexpr std::size_t whole = sizeof(shelf_vtable);

/// A copy of the table this side serves, with room for a newer table's
/// generation past it, to change and read back.
struct table_copy {
  std::uintptr_t words[sizeof(shelf_vtable) / sizeof(std::uintptr_t) + 2] = {};
  table_copy() {
    std::memcpy(words, &guatiao::detail::served_table<sk::shelf, capped_pantry, guatiao::detail::as_provider>,
                sizeof(shelf_vtable));
  }
  shelf_vtable& table() { return *reinterpret_cast<shelf_vtable*>(words); }
  void size(std::size_t n) { table().header.struct_size = static_cast<std::uint32_t>(n); }
  guatiao::result<guatiao::remote<sk::shelf>> bind(std::size_t given) {
    return guatiao::try_bind_table<sk::shelf>(words, given, nullptr);
  }
};

std::string refusal(guatiao::result<guatiao::remote<sk::shelf>>&& r) {
  if (r.ok()) return "taken";
  return r.code() == guatiao::status::wrong_kind ? r.error().message() : "status " + std::to_string(int(r.code()));
}

void tables_read_under_every_rule() {
  CHECK(sk::shelf::floor_size() == floor_size && sk::shelf::generation_count == 2);
  {
    table_copy t;
    auto r = MUST(t.bind(whole));
    CHECK(r.generations() == 2 && r.has_capacity() && r.has_count());
  }
  {
    // Ending before generation 1: taken, its slots absent.
    table_copy t;
    t.size(floor_size);
    auto r = MUST(t.bind(whole));
    CHECK(r.generations() == 1 && !r.has_capacity() && r.has_count());
    CHECK(r.try_capacity().code() == guatiao::status::unsupported);
    auto given = MUST(table_copy().bind(floor_size));
    CHECK_MSG(given.generations() == 1 && !given.has_capacity(), "what the holder gives bounds the reading too");
  }
  {
    // A word of 0 and every slot of the generation null: not offered.
    table_copy t;
    t.table().shelf_generation_1 = 0;
    t.table().capacity = nullptr;
    auto r = MUST(t.bind(whole));
    CHECK(r.generations() == 1 && !r.has_capacity());
  }
  {
    table_copy t;
    t.table().shelf_generation_1 = 0;
    CHECK(refusal(t.bind(whole)) ==
          "generation 1 of `shelf` fills a slot and its hash word is 0: a table offering a generation writes its hash "
          "there");
  }
  {
    table_copy t;
    t.table().shelf_generation_1 = 0x1234;
    CHECK(refusal(t.bind(whole)) == "generation 1 of `shelf` was built from another declaration (0x00001234, expected " +
                                         guatiao::detail::hex8(SHELF_GENERATION_1) + ")");
  }
  {
    table_copy t;
    t.size(floor_size + word);
    CHECK(refusal(t.bind(whole)) == "the shelf table is " + std::to_string(floor_size + word) +
                                        " bytes, which is where no generation of the kind ends: " +
                                        std::to_string(floor_size) + " or " + std::to_string(whole) +
                                        " bytes, or more than " + std::to_string(whole));
  }
  {
    // A newer table: a generation past this side's, whose word holds a
    // hash this side does not know, is never read.
    table_copy t;
    t.words[whole / word] = 0xdead;
    t.words[whole / word + 1] = 0xbeef;
    t.size(whole + 2 * word);
    auto r = MUST(t.bind(whole + 2 * word));
    CHECK(r.generations() == 2 && r.has_capacity() && r.has_count());
  }
  {
    // A smaller table than generation 0 is not of the kind.
    table_copy t;
    t.size(floor_size - word);
    CHECK(refusal(t.bind(whole)) == "a table that is not of kind shelf");
  }
}

/// A basket the host hands over is read under the same rules: one whose
/// word holds another hash is refused, saying so, and let go.
void a_basket_handed_over_is_read_under_the_same_rules() {
  guatiao::registry reg = MUST(guatiao::registry::try_open("cpp-generations", "0.1"));
  MUST(reg.try_register_library<&cpp_shelves>("cpp_shelves"));
  auto shelf = MUST(sk::shelf::try_bind(reg, "cpp_shelves_pantry"));
  static bool destroyed;
  destroyed = false;
  static basket_vtable forged = [] {
    basket_vtable t = guatiao::detail::served_table<sk::basket, recording, guatiao::detail::as_owned>;
    t.basket_generation_1 = 7;
    t.destroy = [](void*) { destroyed = true; };
    return t;
  }();
  std::vector<std::string> told;
  recording kept{&told};
  guatiao_object raw{&forged, sizeof forged, &kept};
  auto packed = shelf.try_pack(guatiao::object<sk::basket>::adopt(raw));
  CHECK(packed.code() == guatiao::status::wrong_kind);
  CHECK(!packed.ok() && packed.error().message() ==
                            "an object that is not of its kind: generation 1 of `basket` was built from another "
                            "declaration (0x00000007, expected " +
                                guatiao::detail::hex8(BASKET_GENERATION_1) + ")");
  CHECK_MSG(destroyed && told.empty(), "the refused basket is let go, never called");
}

// ---- the shared vectors ------------------------------------------------------------

std::string json_of(guatiao::view v);

std::string json_string(std::string_view s) {
  std::string out = "\"";
  for (char c : s) {
    if (c == '"' || c == '\\') out += '\\';
    out += c;
  }
  return out + "\"";
}

/// The vector's kind as a kinds document holds it: what the library reads.
std::string json_of(guatiao::view v) {
  if (v.is_null()) return "null";
  if (auto b = v.boolean()) return *b ? "true" : "false";
  if (auto s = v.string()) return json_string(*s);
  if (auto t = v.number_text()) return std::string(*t);
  if (v.tag() == guatiao::tag::map) {
    std::string out = "{";
    bool first = true;
    for (guatiao::entry e : v.as_map()) {
      out += (first ? "" : ",") + json_string(e.key) + ":" + json_of(e.value);
      first = false;
    }
    return out + "}";
  }
  if (v.tag() == guatiao::tag::list) {
    std::string out = "[";
    for (std::size_t i = 0; i < v.size(); ++i) out += (i ? "," : "") + json_of(v[i]);
    return out + "]";
  }
  return std::to_string(v.int_or(0));
}

std::string kind_json(guatiao::view vector) {
  return "{\"name\":" + json_string(vector["name"].string_or("")) + ",\"object\":" + json_of(vector["object"]) +
         ",\"slots\":" + json_of(vector["slots"]) + "}";
}

guatiao_status generation_hash(const std::string& kind, std::uint32_t n, std::uint32_t& out, std::string& why) {
  guatiao_value w{};
  guatiao_status s = guatiao_kind_generation_hash(guatiao_str{reinterpret_cast<const std::uint8_t*>(kind.data()), kind.size()},
                                                  n, guatiao::default_alloc(), &out, &w);
  guatiao::value words = guatiao::value::adopt(w);
  why = std::string(words.string_or(""));
  return s;
}

void the_shared_vectors() {
  guatiao::value doc = MUST(gt_test::read_json(gt_test::read_repo_file("crates/guatiao-derive/tests/vectors/floor_hash.json")));
  guatiao::view grown_kinds = doc["generations"];
  CHECK(grown_kinds.size() == 2);
  for (std::size_t i = 0; i < grown_kinds.size(); ++i) {
    guatiao::view v = grown_kinds[i];
    const std::string kind = kind_json(v);
    const std::string name(v["name"].string_or("?"));
    std::uint32_t hash = 0;
    std::string why;
    CHECK_MSG(generation_hash(kind, 0, hash, why) == GUATIAO_OK && hash == v["floor_hash"].int_or(-1),
              name + ": generation 0 is the floor hash");
    const std::size_t n = v["generations"].size();
    for (std::size_t g = 1; g <= n; ++g) {
      CHECK_MSG(generation_hash(kind, static_cast<std::uint32_t>(g), hash, why) == GUATIAO_OK &&
                    hash == v["generations"][g - 1].int_or(-1),
                name + ": generation " + std::to_string(g));
    }
    CHECK_MSG(generation_hash(kind, static_cast<std::uint32_t>(n + 1), hash, why) == GUATIAO_ERR_NOT_FOUND,
              name + ": one past the last generation");
  }
  guatiao::view refused = doc["generations_refused"];
  CHECK(refused.size() == 3);
  for (std::size_t i = 0; i < refused.size(); ++i) {
    guatiao::view v = refused[i];
    std::uint32_t hash = 0;
    std::string why;
    const std::string name(v["name"].string_or("?"));
    CHECK_MSG(generation_hash(kind_json(v), 0, hash, why) != GUATIAO_OK &&
                  why.find(std::string(v["why"].string_or("?"))) != std::string::npos,
              name + ": refused, saying `" + std::string(v["why"].string_or("?")) + "`; said `" + why + "`");
  }
}
#endif

}  // namespace

int main() {
  a_host_over_both_libraries();
  rust_reads_this_sides_shelf();
#if GT_GROWN
  tables_read_under_every_rule();
  a_basket_handed_over_is_read_under_the_same_rules();
  the_shared_vectors();
  CHECK(guatiao::detail::live().load() == 0);
  return gt_test::finish("generations");
#else
  CHECK(guatiao::detail::live().load() == 0);
  return gt_test::finish("generations, born");
#endif
}
