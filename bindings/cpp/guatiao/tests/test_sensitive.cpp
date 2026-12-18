// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Secrets in C++: wiping_alloc(), is_sensitive(), operator<< hiding
// secrets as [sensitive], reveal(f) calling f with a read-only span over
// the node's own bytes (and the refusals while it runs), wipe()
// overwriting non-wiping trees, item and std::string temporaries zeroed
// over their capacity, and sensitive kind slots answering values kept in
// the wiping allocator.

#include "support/guatiao_counting_default.hpp"  // first: it names the default allocator

#include "kind_check/vault_kind.hpp"

extern "C" {
typedef struct gate_vtable {
  guatiao_kind_header header;
  guatiao_status (*open)(void* ctx, guatiao_str key, guatiao_value* out, guatiao_provider_error* err);
  guatiao_status (*unlock)(void* ctx, guatiao_str pass, guatiao_bytes salt, guatiao_value* out,
                           guatiao_provider_error* err);
  guatiao_status (*dump)(void* ctx, guatiao_map* out, guatiao_provider_error* err);
  guatiao_status (*lines)(void* ctx, guatiao_list* out, guatiao_provider_error* err);
} gate_vtable;
}
#define gate_vtable_FLOOR_HASH 987654321u

namespace gt_gate {

GUATIAO_KIND(gate, gate_vtable,
             (required, open, guatiao::value(std::string_view)),
             (required_sensitive, unlock, guatiao::value(std::string_view, guatiao::bytes_view)),
             (required_sensitive, dump, guatiao::map()),
             (required_sensitive, lines, guatiao::list()));

}  // namespace gt_gate

#include <cstdlib>
#include <cstring>
#include <sstream>
#include <string>
#include <type_traits>

#include "support/harness.hpp"

// Every heap block the C++ runtime frees while `armed`, scanned for the
// bytes `needle` names: what an unwiped temporary leaves behind. Each
// block records its size in a prefix, so the scan sees exactly what the
// program wrote, capacity included. What this cannot see: copies on the
// stack or in registers, a block the standard library never frees through
// operator delete, and the caller's own string.
namespace heap_watch {
constexpr std::size_t kPrefix = 16;
bool armed = false;
std::string needle;
int hits = 0;
inline void scan(const void* p, std::size_t n) noexcept {
  if (!armed || needle.empty() || n < needle.size()) return;
  const char* b = static_cast<const char*>(p);
  for (std::size_t i = 0; i + needle.size() <= n; ++i)
    if (std::memcmp(b + i, needle.data(), needle.size()) == 0) {
      ++hits;
      return;
    }
}
inline void* take(std::size_t n) noexcept {
  void* b = std::malloc(n + kPrefix);
  if (!b) std::abort();
  *static_cast<std::size_t*>(b) = n;
  return static_cast<char*>(b) + kPrefix;
}
inline void give(void* p) noexcept {
  if (!p) return;
  char* b = static_cast<char*>(p) - kPrefix;
  scan(p, *reinterpret_cast<std::size_t*>(b));
  std::free(b);
}
/// Runs `f` with the watch on; the number of freed blocks that held `n`.
template <class F>
int count_leaks(std::string_view n, F&& f) {
  needle.assign(n);
  hits = 0;
  armed = true;
  f();
  armed = false;
  return hits;
}
}  // namespace heap_watch

void* operator new(std::size_t n) { return heap_watch::take(n); }
void* operator new[](std::size_t n) { return heap_watch::take(n); }
void operator delete(void* p) noexcept { heap_watch::give(p); }
void operator delete[](void* p) noexcept { heap_watch::give(p); }
void operator delete(void* p, std::size_t) noexcept { heap_watch::give(p); }
void operator delete[](void* p, std::size_t) noexcept { heap_watch::give(p); }

namespace {

using guatiao::item;

/// What a revealed secret reads as, copied out inside the callback.
template <class R>
std::string secret_of(const R& r) {
  return MUST(r.try_reveal([](const guatiao::revealed& x) { return std::string(x.string_view()); }));
}
using gt_test::counted;

constexpr std::string_view kSecret = "hunter2-SECRET-0123456789-abcdefghijklmnopqrstuvwx";

bool lives_in_wiping(const guatiao_value* n) noexcept {
  if (!n) return false;
  const guatiao_alloc* recorded = guatiao::detail::recorded(*n);
  return guatiao_alloc_is_wiping(recorded);
}

std::string printed(guatiao::view v) {
  std::ostringstream os;
  os << v;
  return os.str();
}

/// Allocator over malloc/free that counts freed blocks still holding
/// `kSecret`, to prove wipe() and moves overwrite before freeing.
class watching {
 public:
  watching() noexcept {
    a_.struct_size = static_cast<std::uint32_t>(sizeof(guatiao_alloc));
    a_.ctx = this;
    a_.alloc = &watching::alloc_fn;
    a_.free = &watching::free_fn;
    a_.release = nullptr;
    a_.flags = 0;
  }
  const guatiao_alloc* get() const noexcept { return &a_; }
  /// Sets the allocator's `flags` word.
  void set_flags(std::uint32_t flags) noexcept { a_.flags = flags; }
  int held() const noexcept { return held_; }
  void reset_held() noexcept { held_ = 0; }

 private:
  static void* alloc_fn(void*, std::size_t size, std::size_t) { return std::malloc(size); }
  static void free_fn(void* ctx, void* p, std::size_t size, std::size_t) {
    if (!p) return;
    auto* self = static_cast<watching*>(ctx);
    if (size >= kSecret.size()) {
      const char* buf = static_cast<const char*>(p);
      for (std::size_t i = 0; i + kSecret.size() <= size; ++i) {
        if (std::memcmp(buf + i, kSecret.data(), kSecret.size()) == 0) {
          ++self->held_;
          break;
        }
      }
    }
    std::free(p);
  }
  guatiao_alloc a_{};
  int held_ = 0;
};

struct keeper {
  guatiao::result<guatiao::value> read(std::string_view key) {
    if (key == "bad") return guatiao::error(guatiao::status::bad_value, "bad key: " + std::string(kSecret));
    return guatiao::try_make(item::map({{"key", key}, {"secret", kSecret}}));
  }
  guatiao::result<guatiao::map> every() { return guatiao::map::try_of({{"one", kSecret}}); }
  // A string shorter than its buffer: the rest of the buffer still holds a
  // copy of the secret, which wiping only the length would leave.
  std::string pin() {
    std::string s;
    s.reserve(2 * kSecret.size());
    s += kSecret;
    s += kSecret;
    s.resize(kSecret.size());
    return s;
  }
  std::string label() { return "keeper"; }
  void touch(guatiao::map_ref) {}
  void keep(guatiao::value) {}
};

struct native_keeper {
  guatiao::result<guatiao::value> read(std::string_view key) {
    return guatiao::try_make(item::map({{"key", key}, {"secret", kSecret}}), guatiao::wiping_alloc());
  }
  guatiao::result<guatiao::map> every() {
    return guatiao::map::try_of({{"one", kSecret}}, guatiao::wiping_alloc());
  }
  guatiao::result<guatiao::value> pin() {
    return guatiao::try_make(item(kSecret), guatiao::wiping_alloc());
  }
  std::string hint() { return std::string(kSecret); }
  std::string label() { return "native"; }
  void touch(guatiao::map_ref) {}
  void keep(guatiao::value) {}
};

struct box_impl {
  guatiao::result<guatiao::value> secret() {
    return guatiao::try_make(item(kSecret), guatiao::wiping_alloc());
  }
};

guatiao::library vault_lib() {
  guatiao::library lib("cpp_vault", "1.0.0");
  lib.single<keeper, gt_vault::vault>("keeper");
  lib.single<native_keeper, gt_vault::vault>("native");
  return lib;
}

/// Raw C provider that ignores the carrier and builds in `watching`, to
/// verify calling a sensitive slot moves and wipes the provider's block.
watching& careless_watch() {
  static watching w;
  return w;
}

guatiao_status careless_read(void*, guatiao_str, guatiao_value* out, guatiao_provider_error*) {
  return guatiao_value_string(careless_watch().get(), {reinterpret_cast<const std::uint8_t*>(kSecret.data()), kSecret.size()}, out);
}
guatiao_status careless_every(void*, guatiao_map*, guatiao_provider_error*) { return GUATIAO_OK; }
guatiao_status careless_pin(void*, guatiao_string* out) {
  guatiao_value v{};
  guatiao_status s = guatiao_value_string(careless_watch().get(), {reinterpret_cast<const std::uint8_t*>(kSecret.data()), kSecret.size()}, &v);
  if (s != GUATIAO_OK) return s;
  *out = v.payload.text;
  return GUATIAO_OK;
}
guatiao_status careless_label(void*, guatiao_string* out) {
  guatiao_value v{};
  guatiao_status s = guatiao_value_string(careless_watch().get(), {reinterpret_cast<const std::uint8_t*>("c"), 1}, &v);
  if (s != GUATIAO_OK) return s;
  *out = v.payload.text;
  return GUATIAO_OK;
}
guatiao_status refusing_read(void*, guatiao_str, guatiao_value* out, guatiao_provider_error*) {
  guatiao_status s = guatiao_value_string(careless_watch().get(), {reinterpret_cast<const std::uint8_t*>(kSecret.data()), kSecret.size()}, out);
  return s == GUATIAO_OK ? GUATIAO_ERR_BAD_VALUE : s;
}
guatiao_status refusing_pin(void*, guatiao_string* out) {
  guatiao_value v{};
  guatiao_status s = guatiao_value_string(careless_watch().get(), {reinterpret_cast<const std::uint8_t*>(kSecret.data()), kSecret.size()}, &v);
  if (s != GUATIAO_OK) return s;
  *out = v.payload.text;
  return GUATIAO_ERR_BAD_VALUE;
}
guatiao_status careless_touch(void*, guatiao_map*) { return GUATIAO_OK; }
guatiao_status careless_keep(void*, guatiao_value* v) {
  guatiao_value_free(v);
  return GUATIAO_OK;
}

// What a sensitive slot's arguments looked like to the provider that read them.
const std::uint8_t* g_seen_text = nullptr;
const std::uint8_t* g_seen_bytes = nullptr;
std::string g_seen_pass;
std::string g_seen_salt;

std::string refusal_words(std::string_view slot) { return std::string(slot) + " refused: " + std::string(kSecret); }

struct gatekeeper {
  guatiao::result<guatiao::value> open(std::string_view) {
    return guatiao::error(guatiao::status::bad_value, refusal_words("open"));
  }
  guatiao::result<guatiao::value> unlock(std::string_view pass, guatiao::bytes_view salt) {
    g_seen_text = reinterpret_cast<const std::uint8_t*>(pass.data());
    g_seen_bytes = salt.data();
    g_seen_pass = std::string(pass);
    g_seen_salt.assign(reinterpret_cast<const char*>(salt.data()), salt.size());
    return guatiao::error(guatiao::status::bad_value, refusal_words("unlock"));
  }
  guatiao::result<guatiao::map> dump() { return guatiao::error(guatiao::status::bad_value, refusal_words("dump")); }
  guatiao::result<guatiao::list> lines() { return guatiao::error(guatiao::status::bad_value, refusal_words("lines")); }
};

guatiao::library gate_lib() {
  guatiao::library lib("cpp_gate", "1.0.0");
  lib.single<gatekeeper, gt_gate::gate>("gatekeeper");
  return lib;
}

/// A foreign table's words and trees, built in `watching` and refused.
watching& foreign_watch() {
  static watching w;
  return w;
}
guatiao_status foreign_words(guatiao_status s, std::string_view slot, guatiao_provider_error* err,
                             bool with_secret = true) {
  std::string words = with_secret ? refusal_words(slot) : std::string(slot) + " refused";
  guatiao_value v{};
  guatiao_status made = guatiao_value_string(
      foreign_watch().get(), {reinterpret_cast<const std::uint8_t*>(words.data()), words.size()}, &v);
  if (made != GUATIAO_OK) return made;
  err->message = v.payload.text;
  return s;
}
guatiao_status foreign_open(void*, guatiao_str, guatiao_value*, guatiao_provider_error* err) {
  return foreign_words(GUATIAO_ERR_BAD_VALUE, "open", err);
}
guatiao_status foreign_unlock(void*, guatiao_str, guatiao_bytes, guatiao_value*, guatiao_provider_error* err) {
  return foreign_words(GUATIAO_ERR_BAD_VALUE, "unlock", err);
}
guatiao_status foreign_dump(void*, guatiao_map* out, guatiao_provider_error* err) {
  guatiao::value v = MUST(guatiao::try_make(item::map({{"k", kSecret}}), foreign_watch().get()));
  *out = v.release().payload.map;
  return foreign_words(GUATIAO_ERR_BAD_VALUE, "dump", err, false);
}
guatiao_status foreign_lines(void*, guatiao_list* out, guatiao_provider_error* err) {
  guatiao::value v = MUST(guatiao::try_make(item::list({kSecret}), foreign_watch().get()));
  *out = v.release().payload.list;
  return foreign_words(GUATIAO_ERR_BAD_VALUE, "lines", err, false);
}

/// The refusals of a sensitive slot carry `[sensitive]`, never the words; a
/// plain slot's keep theirs. The caller's copy of the words is never made,
/// and a foreign provider's blocks are overwritten before they are freed.
void sensitive_refusals_are_not_read() {
  guatiao::registry reg = MUST(guatiao::registry::try_open("cpp-gate", "0.1", counted().get()));
  MUST(reg.try_register_library<&gate_lib>("cpp_gate"));
  auto g = MUST(gt_gate::gate::try_bind(reg, "cpp_gate_gatekeeper"));

  auto plain = g.try_open("k");
  CHECK(plain.code() == guatiao::status::bad_value);
  CHECK(plain.error().message() == refusal_words("open"));

  const std::string pass = "pass-" + std::string(kSecret);
  const std::string salt = "salt-" + std::string(kSecret);
  auto check_hidden = [&](const auto& r) {
    CHECK(r.code() == guatiao::status::bad_value);
    CHECK(r.error().message() == "[sensitive]");
    CHECK(std::string(r.error().what()) == "[sensitive]");
  };
  check_hidden(g.try_unlock(pass, guatiao::bytes_view::of(salt)));
  check_hidden(g.try_dump());
  check_hidden(g.try_lines());

#if GUATIAO_EXCEPTIONS
  bool threw = false;
  try {
    (void)g.dump();
  } catch (const guatiao::error& e) {
    threw = e.code() == guatiao::status::bad_value && std::string(e.what()) == "[sensitive]";
  }
  CHECK(threw);
  threw = false;
  try {
    (void)g.open("k");
  } catch (const guatiao::error& e) {
    threw = std::string(e.what()) == refusal_words("open");
  }
  CHECK(threw);
#endif

  // The arguments reach a sensitive slot as copies in the wiping allocator,
  // equal to what the caller lent.
  CHECK(g_seen_text != nullptr && g_seen_bytes != nullptr);
  CHECK(g_seen_text != reinterpret_cast<const std::uint8_t*>(pass.data()));
  CHECK(g_seen_bytes != reinterpret_cast<const std::uint8_t*>(salt.data()));
  CHECK(g_seen_pass == pass);
  CHECK(g_seen_salt == salt);

  // A foreign table: its words and trees built in a watching allocator are
  // overwritten before they are freed (the map and list refusals carry no
  // secret in their words, so only the refused tree is watched).
  gate_vtable table{};
  table.header.struct_size = static_cast<std::uint32_t>(sizeof(gate_vtable));
  table.header.floor_hash = gate_vtable_FLOOR_HASH;
  table.open = &foreign_open;
  table.unlock = &foreign_unlock;
  table.dump = &foreign_dump;
  table.lines = &foreign_lines;
  auto fg = MUST(guatiao::try_bind_table<gt_gate::gate>(&table, sizeof table, nullptr, counted().get()));

  foreign_watch().reset_held();
  auto fplain = fg.try_open("k");
  CHECK(fplain.error().message() == refusal_words("open"));
  CHECK_MSG(foreign_watch().held() >= 1, "the control sees a plain slot's words freed unwiped");

  foreign_watch().reset_held();
  check_hidden(fg.try_unlock(pass, guatiao::bytes_view::of(salt)));
  CHECK(foreign_watch().held() == 0);
  check_hidden(fg.try_dump());
  CHECK(foreign_watch().held() == 0);
  check_hidden(fg.try_lines());
  CHECK(foreign_watch().held() == 0);
}

void wiping_allocator_and_is_sensitive() {
  CHECK(guatiao_alloc_is_wiping(guatiao::wiping_alloc()));
  CHECK(!guatiao_alloc_is_wiping(guatiao::system_alloc()));
  CHECK(!guatiao_alloc_is_wiping(counted().get()));
  CHECK(guatiao::wiping_alloc() == guatiao::wiping_alloc());

  guatiao::value secret = MUST(guatiao::try_make(item::map({{"user", "alice"}, {"password", kSecret}}),
                                                 guatiao::wiping_alloc()));
  CHECK(secret.is_sensitive());
  CHECK(lives_in_wiping(secret.raw()));
  CHECK(counted().live() == 0);
  std::string shown = printed(secret);
  CHECK(shown == "[sensitive]");
  CHECK(shown.find("hunter2") == std::string::npos);

  guatiao::value cloned = MUST(secret.try_clone());
  CHECK(cloned.is_sensitive());
  CHECK(lives_in_wiping(cloned.raw()));
  CHECK(counted().live() == 0);

  guatiao::value plain = MUST(guatiao::try_make(item::map({{"user", "alice"}})));
  CHECK(!plain.is_sensitive());
  CHECK(printed(plain).find("alice") != std::string::npos);
  CHECK(!plain["missing"].is_sensitive());
  CHECK(printed(plain["missing"]) == "absent");
  CHECK(printed(guatiao::value::null()) == "null");

  // A secret stored inside a plain map or list stays in the wiping
  // allocator and prints as [sensitive].
  guatiao::value leaf = MUST(guatiao::try_make(item(kSecret), guatiao::wiping_alloc()));
  MUST(plain.try_set("token", std::move(leaf)));
  CHECK(plain.is_sensitive());
  CHECK(lives_in_wiping(plain["token"].raw()));
  std::string map_shown = printed(plain);
  CHECK(map_shown.find("[sensitive]") != std::string::npos);
  CHECK(map_shown.find("hunter2") == std::string::npos);

  guatiao::value items = MUST(guatiao::try_make(item::list({"ok"})));
  MUST(items.try_push(MUST(guatiao::try_make(item(kSecret), guatiao::wiping_alloc()))));
  CHECK(items.is_sensitive());
  CHECK(printed(items).find("[sensitive]") != std::string::npos);
  CHECK(printed(items).find("hunter2") == std::string::npos);

  guatiao::map wmap = MUST(guatiao::map::try_of({{"k", kSecret}}, guatiao::wiping_alloc()));
  guatiao::list wlist = MUST(guatiao::list::try_of({kSecret}, guatiao::wiping_alloc()));
  CHECK(wmap.is_sensitive() && wlist.is_sensitive());
  CHECK(printed(wmap) == "[sensitive]");
  CHECK(printed(wlist) == "[sensitive]");
}

void reveal_reads_in_place_without_copy() {
  guatiao::value s = MUST(guatiao::try_make(item(kSecret), guatiao::wiping_alloc()));
  {
    auto done = s.try_reveal([&](const guatiao::revealed& r) {
      CHECK(r.data() == s.raw()->payload.text.ptr);
      CHECK(r.size() == kSecret.size());
      CHECK(!r.empty());
      CHECK(static_cast<std::size_t>(r.end() - r.begin()) == kSecret.size());
      CHECK(r[0] == static_cast<std::uint8_t>('h'));
      CHECK(r.string_view() == kSecret);
      CHECK(r.bytes() == guatiao::bytes_view::of(kSecret));
      CHECK(MUST(s.try_reveal([&](const guatiao::revealed& r2) { return r == r2; })));
    });
    CHECK(done.ok());
  }

  guatiao::value num = MUST(guatiao::try_make(item::number("98765432109876543210"), guatiao::wiping_alloc()));
  CHECK(secret_of(num) == "98765432109876543210");
  CHECK(MUST(num.try_reveal([&](const guatiao::revealed& r) { return r.data() == num.raw()->payload.number.ptr; })));

  const std::uint8_t raw_bytes[] = {0x00, 0x41, 0xff};
  guatiao::value b = MUST(guatiao::try_make(item::bytes({raw_bytes, sizeof raw_bytes}), guatiao::wiping_alloc()));
  CHECK(MUST(b.try_reveal([&](const guatiao::revealed& r) {
    return r.data() == b.raw()->payload.bytes.ptr && r.bytes() == guatiao::bytes_view(raw_bytes, sizeof raw_bytes);
  })));

  guatiao::value empty_s = MUST(guatiao::try_make(item(""), guatiao::wiping_alloc()));
  CHECK(MUST(empty_s.try_reveal([](const guatiao::revealed& r) { return r.empty(); })));

  // Equality reads every byte of the longer span.
  guatiao::value x = MUST(guatiao::try_make(item("abcdef"), guatiao::wiping_alloc()));
  guatiao::value same = MUST(guatiao::try_make(item("abcdef"), guatiao::wiping_alloc()));
  guatiao::value last = MUST(guatiao::try_make(item("abcdeg"), guatiao::wiping_alloc()));
  guatiao::value first = MUST(guatiao::try_make(item("xbcdef"), guatiao::wiping_alloc()));
  guatiao::value shorter = MUST(guatiao::try_make(item("abcde"), guatiao::wiping_alloc()));
  guatiao::value longer = MUST(guatiao::try_make(item(std::string("abcdef") + '\0'), guatiao::wiping_alloc()));
  auto equals = [&](const guatiao::value& other) {
    return MUST(x.try_reveal([&](const guatiao::revealed& a) {
      return MUST(other.try_reveal([&](const guatiao::revealed& c) { return a == c && !(a != c); }));
    }));
  };
  CHECK(equals(same));
  CHECK(!equals(last));
  CHECK(!equals(first));
  CHECK(!equals(shorter));
  CHECK(!equals(longer));

  guatiao::value m = MUST(guatiao::try_make(item::map({{"a", 1}})));
  guatiao::value vnull = guatiao::value::null();
  guatiao::value vabsent;
  guatiao::value vlist = MUST(guatiao::try_make(item::list({1})));
  guatiao::value vbool = MUST(guatiao::try_make(item(true)));
  bool called = false;
  auto never = [&](const guatiao::revealed&) { called = true; };
  CHECK(m.try_reveal(never).code() == guatiao::status::wrong_kind);
  CHECK(m["missing"].try_reveal(never).code() == guatiao::status::wrong_kind);
  CHECK(vnull.try_reveal(never).code() == guatiao::status::wrong_kind);
  CHECK(vabsent.try_reveal(never).code() == guatiao::status::wrong_kind);
  CHECK(vlist.try_reveal(never).code() == guatiao::status::wrong_kind);
  CHECK(vbool.try_reveal(never).code() == guatiao::status::wrong_kind);
  CHECK(!called);

  // A callback that cannot throw makes the call noexcept, and building the
  // refusal allocates nothing.
  auto quiet = [](const guatiao::revealed&) noexcept { return 1; };
  auto loud = [](const guatiao::revealed&) { return 1; };
  static_assert(noexcept(s.try_reveal(quiet)), "a noexcept callback makes try_reveal noexcept");
  static_assert(!noexcept(s.try_reveal(loud)), "try_reveal is noexcept only as its callback is");

#if GUATIAO_EXCEPTIONS
  CHECK(s.reveal([](const guatiao::revealed& r) { return std::string(r.string_view()); }) == kSecret);
  bool threw = false;
  try {
    m.reveal(never);
  } catch (const guatiao::error& e) {
    threw = e.code() == guatiao::status::wrong_kind;
  }
  CHECK(threw);
  // A callback that throws leaves the value writable again.
  guatiao::value t = MUST(guatiao::try_make(item(kSecret), guatiao::wiping_alloc()));
  bool escaped = false;
  try {
    t.reveal([](const guatiao::revealed&) { throw 7; });
  } catch (int) {
    escaped = true;
  }
  CHECK(escaped);
  CHECK(t.wipe());
#endif
}

/// While a callback reads a secret, nothing that would free or move it
/// goes through: the binding answers busy, and the callback's span stays
/// what it was.
void reveal_refuses_changes_while_it_runs() {
  watching w;
  guatiao::value tree = MUST(guatiao::try_make(item::map({{"token", kSecret}, {"n", 1}}), w.get()));
  guatiao::value text = MUST(guatiao::try_make(item(kSecret), w.get()));
  guatiao::value bytes = MUST(guatiao::try_make(item::bytes(guatiao::bytes_view::of(kSecret)), w.get()));
  guatiao::value list = MUST(guatiao::try_make(item::list({kSecret}), w.get()));

  const std::uint8_t* before = tree["token"].raw()->payload.text.ptr;
  bool inside = false;
  auto done = tree["token"].try_reveal([&](const guatiao::revealed& r) {
    inside = true;
    CHECK(r.data() == before);
    CHECK(!tree.wipe());
    CHECK(tree.try_set("more", item("x")).code() == guatiao::status::busy);
    CHECK(tree.try_set("more", guatiao::value::null()).code() == guatiao::status::busy);
  });
  (void)done;
  CHECK(inside);

  // Each write is refused, with its argument left alone.
  auto refused = [&](auto&& write) {
    bool ran = false;
    CHECK(text.try_reveal([&](const guatiao::revealed& r) {
      ran = true;
      write();
      CHECK(r.string_view() == kSecret);
    }).ok());
    CHECK(ran);
  };
  refused([&] { CHECK(tree.try_erase("n").code() == guatiao::status::busy); });
  refused([&] { CHECK(tree.try_clear().code() == guatiao::status::busy); });
  refused([&] { CHECK(list.try_push(item("x")).code() == guatiao::status::busy); });
  refused([&] {
    guatiao::value extra = MUST(guatiao::try_make(item("extra")));
    CHECK(list.try_push(std::move(extra)).code() == guatiao::status::busy);
    CHECK(extra.is_string());
  });
  refused([&] { CHECK(list.try_erase_at(0).code() == guatiao::status::busy); });
  refused([&] { CHECK(text.ref().try_append("x").code() == guatiao::status::busy); });
  refused([&] { CHECK(bytes.ref().try_append(guatiao::bytes_view::of(std::string_view("x"))).code() == guatiao::status::busy); });
  refused([&] { CHECK(tree.ref().try_update(tree.get()).code() == guatiao::status::busy); });
  refused([&] {
    guatiao::value other = MUST(guatiao::try_make(item("other")));
    CHECK(!text.ref().assign(std::move(other)));
    CHECK(other.is_string());
  });
  refused([&] { CHECK(!text.wipe()); });
  guatiao::map m = MUST(guatiao::map::try_of({{"a", kSecret}}, w.get()));
  guatiao::list l = MUST(guatiao::list::try_of({kSecret}, w.get()));
  refused([&] {
    CHECK(!m.wipe());
    CHECK(m.size() == 1);
    CHECK(!l.wipe());
    CHECK(l.size() == 1);
  });
  CHECK(text.is_string() && tree.size() == 2 && list.size() == 1);

  // It is a callback's duration, not a mode: afterwards every write goes through.
  CHECK(tree.try_set("more", item("x")).ok());
  CHECK(list.try_push(item("x")).ok());
  CHECK(text.wipe());
  CHECK(tree.wipe() && bytes.wipe() && list.wipe() && m.wipe() && l.wipe());
  CHECK(w.held() == 0);
}

void wipe_overwrites_non_wiping_trees() {
  watching control;
  {
    guatiao::value v = MUST(guatiao::try_make(item::map({{"password", kSecret}, {std::string(kSecret), 1}}), control.get()));
  }
  CHECK_MSG(control.held() >= 2, "the control sees secrets freed unwiped");

  watching w;
  {
    guatiao::value v = MUST(guatiao::try_make(item::map({{"password", kSecret}, {std::string(kSecret), 1}}), w.get()));
    v.wipe();
    CHECK(w.held() == 0);
    CHECK(v.is_null());
    CHECK(!v.is_sensitive());
  }
  CHECK(w.held() == 0);

  {
    guatiao::map m = MUST(guatiao::map::try_of({{"password", kSecret}}, w.get()));
    m.wipe();
    CHECK(w.held() == 0);
    CHECK(m.is_map() && m.size() == 0);
  }
  CHECK(w.held() == 0);

  {
    guatiao::list l = MUST(guatiao::list::try_of({kSecret}, w.get()));
    l.wipe();
    CHECK(w.held() == 0);
    CHECK(l.is_list() && l.size() == 0);
  }
  CHECK(w.held() == 0);
}

void an_allocator_claiming_the_wipes_bit_is_wiping() {
  watching w;
  CHECK(!guatiao_alloc_is_wiping(w.get()));
  {
    guatiao::value v = MUST(guatiao::try_make(item::map({{"password", kSecret}}), w.get()));
    CHECK(!v.is_sensitive());
  }
  w.set_flags(GUATIAO_ALLOC_WIPES);
  CHECK(guatiao_alloc_is_wiping(w.get()));
  {
    guatiao::value v = MUST(guatiao::try_make(item::map({{"password", kSecret}}), w.get()));
    CHECK(v.is_sensitive());
  }
  w.set_flags(0x80000000u);
  CHECK(!guatiao_alloc_is_wiping(w.get()));
}

void sensitive_slots_keep_answers_in_wiping_alloc() {
  guatiao::registry reg = MUST(guatiao::registry::try_open("cpp-vault", "0.1", counted().get()));
  MUST(reg.try_register_library<&vault_lib>("cpp_vault"));

  auto v = MUST(gt_vault::vault::try_bind(reg, "cpp_vault_keeper"));
  static_assert(std::is_same_v<decltype(v.try_pin()), guatiao::result<guatiao::value>>,
                "sensitive text slot answers guatiao::result<guatiao::value>");
  static_assert(std::is_same_v<decltype(v.try_label()), guatiao::result<std::string>>,
                "non-sensitive text slot answers guatiao::result<std::string>");

  {
    guatiao::value answer = MUST(v.try_read("k"));
    CHECK(answer.is_sensitive());
    CHECK(lives_in_wiping(answer.raw()));
    CHECK(printed(answer) == "[sensitive]");
    CHECK(secret_of(answer["secret"]) == kSecret);

    guatiao::map every = MUST(v.try_every());
    CHECK(every.is_sensitive());
    CHECK(lives_in_wiping(every.address()));
    CHECK(printed(every) == "[sensitive]");

    guatiao::value pin = MUST(v.try_pin());
    CHECK(pin.is_string());
    CHECK(pin.is_sensitive());
    CHECK(lives_in_wiping(pin.raw()));
    CHECK(secret_of(pin) == kSecret);

    // A tree is not handed to a slot while a callback reads a secret; a call
    // that takes no tree goes through.
    guatiao::value held = MUST(guatiao::try_make(item(kSecret), guatiao::wiping_alloc()));
    CHECK(pin.try_reveal([&](const guatiao::revealed&) {
      CHECK(v.try_keep(std::move(held)).code() == guatiao::status::busy);
      CHECK(held.is_string());
      guatiao::map lent = MUST(guatiao::map::try_of({{"a", 1}}));
      CHECK(v.try_touch(lent.ref()).code() == guatiao::status::busy);
      CHECK(MUST(v.try_label()) == "keeper");
    }).ok());
    MUST(v.try_keep(std::move(held)));
    CHECK(held.is_absent());

    // A sensitive text answer is moved out of the provider's std::string,
    // whose whole buffer is overwritten, not only its length (the copy
    // beyond it lost its first byte to the terminator).
    CHECK(heap_watch::count_leaks(std::string_view(kSecret).substr(4), [&] { guatiao::value again = MUST(v.try_pin()); }) == 0);

    CHECK(!v.has_hint());
    CHECK(v.try_hint().code() == guatiao::status::unsupported);
    CHECK(MUST(v.try_label()) == "keeper");

    // A secret inside a plain lent map stays in the wiping allocator.
    guatiao::map plain = MUST(guatiao::map::try_of({{"user", "alice"}}));
    MUST(plain.try_set("token", MUST(guatiao::try_make(item(kSecret), guatiao::wiping_alloc()))));
    MUST(v.try_touch(plain.ref()));
    CHECK(plain.is_sensitive());
    CHECK(lives_in_wiping(plain["token"].raw()));
    CHECK(printed(plain).find("hunter2") == std::string::npos);

    // Handing over a wiping value leaves the caller ABSENT and frees cleanly.
    guatiao::value handed = MUST(guatiao::try_make(item(kSecret), guatiao::wiping_alloc()));
    MUST(v.try_keep(std::move(handed)));
    CHECK(handed.is_absent());

    // A refusal on a sensitive slot carries its words in the wiping allocator.
    auto refused = v.try_read("bad");
    CHECK(refused.code() == guatiao::status::bad_value);
    auto tbl = reg.provider_table("cpp_vault_keeper", "vault");
    const auto* vt = static_cast<const vault_vtable*>(tbl.first);
    guatiao_value out{};
    guatiao_provider_error err{};
    guatiao_status st = vt->read(reg.provider_ctx("cpp_vault_keeper"),
                                 guatiao::detail::str("bad"), &out, &err);
    CHECK(st == GUATIAO_ERR_BAD_VALUE);
    CHECK(guatiao_alloc_is_wiping(err.message.alloc));
    guatiao::detail::release_string(err.message);
    guatiao_value_free(&out);
  }
  CHECK(counted().live() == 0);

  // Provider returning guatiao::value directly for a sensitive text slot,
  // and implementing the optional_sensitive hint slot.
  auto nv = MUST(gt_vault::vault::try_bind(reg, "cpp_vault_native"));
  {
    guatiao::value pin = MUST(nv.try_pin());
    CHECK(pin.is_sensitive());
    CHECK(secret_of(pin) == kSecret);
    CHECK(nv.has_hint());
    guatiao::value hint = MUST(nv.try_hint());
    CHECK(hint.is_sensitive());
    CHECK(secret_of(hint) == kSecret);
    CHECK(MUST(nv.try_label()) == "native");
  }

  // Raw C table that ignores the carrier: the move into wiping_alloc()
  // overwrites the provider's blocks before freeing them.
  vault_vtable raw_table{};
  raw_table.header.struct_size = static_cast<std::uint32_t>(sizeof(vault_vtable));
  raw_table.header.floor_hash = vault_vtable_FLOOR_HASH;
  raw_table.read = &careless_read;
  raw_table.every = &careless_every;
  raw_table.pin = &careless_pin;
  raw_table.label = &careless_label;
  raw_table.touch = &careless_touch;
  raw_table.keep = &careless_keep;
  careless_watch().reset_held();
  auto cv = MUST(guatiao::try_bind_table<gt_vault::vault>(&raw_table, sizeof raw_table, nullptr, counted().get()));
  {
    guatiao::value r = MUST(cv.try_read("k"));
    CHECK(r.is_sensitive() && lives_in_wiping(r.raw()));
    CHECK(secret_of(r) == kSecret);
    guatiao::value p = MUST(cv.try_pin());
    CHECK(p.is_sensitive() && lives_in_wiping(p.raw()));
    CHECK(secret_of(p) == kSecret);
    CHECK(careless_watch().held() == 0);
  }

  // A raw provider that answers and then refuses: the answer it built in
  // its own allocator is overwritten before it is freed.
  vault_vtable refusing_table = raw_table;
  refusing_table.read = &refusing_read;
  refusing_table.pin = &refusing_pin;
  careless_watch().reset_held();
  auto rv = MUST(guatiao::try_bind_table<gt_vault::vault>(&refusing_table, sizeof refusing_table, nullptr, counted().get()));
  CHECK(rv.try_read("k").code() == guatiao::status::bad_value);
  CHECK(rv.try_pin().code() == guatiao::status::bad_value);
  CHECK(careless_watch().held() == 0);

  // Object kind with a sensitive slot.
  {
    auto box = guatiao::object<gt_vault::token_box>::make<box_impl>();
    guatiao::value sec = MUST(box.try_secret());
    CHECK(sec.is_sensitive() && lives_in_wiping(sec.raw()));
    CHECK(secret_of(sec) == kSecret);
  }
}

/// Keeps the compiler from dropping an allocation nobody reads.
const void* volatile g_escape = nullptr;

/// What an `item` holds is zeroed before its buffers are freed: every
/// block the runtime frees while the watch is on is scanned for the secret.
void item_buffers_are_zeroed() {
  using heap_watch::count_leaks;
  const std::string secret(kSecret);

  // The control: an ordinary string frees its secret, so the scan can see one.
  CHECK(count_leaks(kSecret, [&] {
    std::string s(secret);
    g_escape = s.data();
  }) >= 1);

  CHECK(count_leaks(kSecret, [&] {
    item i{std::string_view(secret)};
    g_escape = &i;
  }) == 0);
  CHECK(count_leaks(kSecret, [&] {
    item i{secret.c_str()};
    item j{secret};
    g_escape = &i;
    g_escape = &j;
  }) == 0);
  CHECK(count_leaks(kSecret, [&] {
    std::string moved(secret);
    item i{std::move(moved)};
    g_escape = &i;
    CHECK(moved.empty());
  }) == 0);
  CHECK(count_leaks(kSecret, [&] {
    item i = item::bytes(guatiao::bytes_view::of(secret));
    g_escape = &i;
  }) == 0);
  CHECK(count_leaks(kSecret, [&] {
    guatiao::value v = MUST(guatiao::try_make(item::map({{"token", secret}, {"list", item::list({secret})}}),
                                              guatiao::wiping_alloc()));
    g_escape = &v;
  }) == 0);

  // A string shorter than its buffer keeps the rest of its bytes there:
  // the control leaks them, the item wipes the whole capacity.
  auto shrunk = [&] {
    std::string s;
    s.reserve(secret.size() * 2);
    s += secret;
    s += secret;
    s.resize(4);
    return s;
  };
  CHECK(count_leaks(kSecret, [&] {
    std::string s = shrunk();
    g_escape = s.data();
  }) >= 1);
  CHECK(count_leaks(kSecret, [&] {
    item i{shrunk()};
    g_escape = &i;
  }) == 0);

  // Copies and assignments wipe what they replace.
  CHECK(count_leaks(kSecret, [&] {
    item a{std::string_view(secret)};
    item b = a;
    item c{item::list({secret})};
    c = a;
    b = item(std::string_view("other"));
    a = std::move(c);
    g_escape = &a;
  }) == 0);

  // A number given as text.
  const std::string digits = "98765432109876543210987654321098765432109876543210";
  CHECK(count_leaks(digits, [&] {
    item i = item::number(digits);
    g_escape = &i;
  }) == 0);
  CHECK(count_leaks(digits, [&] {
    std::string c(digits);
    g_escape = c.data();
  }) >= 1);

  // What it builds is what it was given.
  guatiao::value built = MUST(guatiao::try_make(item::map({{"token", secret}}), guatiao::wiping_alloc()));
  CHECK(secret_of(built["token"]) == kSecret);
  guatiao::value moved_from = MUST(guatiao::try_make(item(std::string(secret)), guatiao::wiping_alloc()));
  CHECK(secret_of(moved_from) == kSecret);
}

void schemas_and_settle_with_secrets() {
  guatiao::value schema = MUST(guatiao::try_make(item::map({
      {"type", "object"},
      {"properties", item::map({{"name", item::map({{"type", "string"}})},
                                {"secret", item::map({{"type", "string"}, {"x-sensitive", true}})}})},
      {"additionalProperties", false},
  })));
  guatiao::value cfg = MUST(guatiao::try_make(item::map({{"name", "alice"}})));
  MUST(cfg.try_set("secret", MUST(guatiao::try_make(item(kSecret), guatiao::wiping_alloc()))));
  guatiao::value redacted = MUST(guatiao::try_redact(schema, cfg, "***"));
  CHECK(!redacted.is_sensitive());
  CHECK(redacted["secret"].string_or("") == "***");

  guatiao::value earlier = MUST(guatiao::try_make(item::map({{"name", "alice"}})));
  guatiao::value merged = MUST(guatiao::try_merge(guatiao::merge_mode::substitute, earlier, cfg));
  CHECK(merged.is_sensitive());
  CHECK(lives_in_wiping(merged["secret"].raw()));
  CHECK(printed(merged).find("hunter2") == std::string::npos);

  guatiao_value raw = cfg.release();
  CHECK(guatiao::detail::settle(raw, counted().get()) == GUATIAO_OK);
  guatiao::value settled = guatiao::value::adopt(raw);
  CHECK(settled.is_sensitive());
  CHECK(lives_in_wiping(settled["secret"].raw()));
}

}  // namespace

int main() {
  wiping_allocator_and_is_sensitive();
  reveal_reads_in_place_without_copy();
  reveal_refuses_changes_while_it_runs();
  item_buffers_are_zeroed();
  wipe_overwrites_non_wiping_trees();
  an_allocator_claiming_the_wipes_bit_is_wiping();
  sensitive_slots_keep_answers_in_wiping_alloc();
  sensitive_refusals_are_not_read();
  schemas_and_settle_with_secrets();
  CHECK_MSG(counted().live() == 0, std::to_string(counted().live()) + " blocks left");
  return gt_test::finish("sensitive");
}
