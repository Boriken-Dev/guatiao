// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Secrets in C++: wiping_alloc(), is_sensitive(), operator<< hiding
// secrets as [sensitive], reveal() returning a scoped read-only span
// over the node's own bytes, wipe() overwriting non-wiping trees, and
// sensitive kind slots answering values kept in the wiping allocator.

#include "support/guatiao_counting_default.hpp"  // first: it names the default allocator

#include "kind_check/vault_kind.hpp"

#include <cstdlib>
#include <cstring>
#include <sstream>
#include <string>
#include <type_traits>

#include "support/harness.hpp"

namespace {

using guatiao::item;
using gt_test::counted;

constexpr std::string_view kSecret = "hunter2-SECRET";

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
  }
  const guatiao_alloc* get() const noexcept { return &a_; }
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
  std::string pin() { return std::string(kSecret); }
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
guatiao_status careless_touch(void*, guatiao_map*) { return GUATIAO_OK; }
guatiao_status careless_keep(void*, guatiao_value* v) {
  guatiao_value_free(v);
  return GUATIAO_OK;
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
    guatiao::revealed r = MUST(s.try_reveal());
    CHECK(r.data() == s.raw()->payload.text.ptr);
    CHECK(r.size() == kSecret.size());
    CHECK(!r.empty());
    CHECK(static_cast<std::size_t>(r.end() - r.begin()) == kSecret.size());
    CHECK(r[0] == static_cast<std::uint8_t>('h'));
    CHECK(r.string_view() == kSecret);
    CHECK(r.bytes() == guatiao::bytes_view::of(kSecret));
    guatiao::revealed r2 = MUST(s.try_reveal());
    CHECK(r == r2);
  }

  guatiao::value num = MUST(guatiao::try_make(item::number("98765432109876543210"), guatiao::wiping_alloc()));
  {
    guatiao::revealed r = MUST(num.try_reveal());
    CHECK(r.data() == num.raw()->payload.number.ptr);
    CHECK(r.string_view() == "98765432109876543210");
    guatiao::revealed moved = std::move(r);
    CHECK(r.empty() && r.data() == nullptr);
    CHECK(moved.string_view() == "98765432109876543210");
  }

  const std::uint8_t raw_bytes[] = {0x00, 0x41, 0xff};
  guatiao::value b = MUST(guatiao::try_make(item::bytes({raw_bytes, sizeof raw_bytes}), guatiao::wiping_alloc()));
  {
    guatiao::revealed r = MUST(b.try_reveal());
    CHECK(r.data() == b.raw()->payload.bytes.ptr);
    CHECK(r.bytes() == guatiao::bytes_view(raw_bytes, sizeof raw_bytes));
  }

  guatiao::value empty_s = MUST(guatiao::try_make(item(""), guatiao::wiping_alloc()));
  CHECK(MUST(empty_s.try_reveal()).empty());

  guatiao::value m = MUST(guatiao::try_make(item::map({{"a", 1}})));
  guatiao::value vnull = guatiao::value::null();
  guatiao::value vabsent;
  guatiao::value vlist = MUST(guatiao::try_make(item::list({1})));
  guatiao::value vbool = MUST(guatiao::try_make(item(true)));
  CHECK(m.try_reveal().code() == guatiao::status::wrong_kind);
  CHECK(m["missing"].try_reveal().code() == guatiao::status::wrong_kind);
  CHECK(vnull.try_reveal().code() == guatiao::status::wrong_kind);
  CHECK(vabsent.try_reveal().code() == guatiao::status::wrong_kind);
  CHECK(vlist.try_reveal().code() == guatiao::status::wrong_kind);
  CHECK(vbool.try_reveal().code() == guatiao::status::wrong_kind);

#if GUATIAO_EXCEPTIONS
  {
    auto r = s.reveal();
    CHECK(r.string_view() == kSecret);
  }
  bool threw = false;
  try {
    (void)m.reveal();
  } catch (const guatiao::error& e) {
    threw = e.code() == guatiao::status::wrong_kind;
  }
  CHECK(threw);
#endif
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
    CHECK(MUST(answer["secret"].try_reveal()).string_view() == kSecret);

    guatiao::map every = MUST(v.try_every());
    CHECK(every.is_sensitive());
    CHECK(lives_in_wiping(every.address()));
    CHECK(printed(every) == "[sensitive]");

    guatiao::value pin = MUST(v.try_pin());
    CHECK(pin.is_string());
    CHECK(pin.is_sensitive());
    CHECK(lives_in_wiping(pin.raw()));
    CHECK(MUST(pin.try_reveal()).string_view() == kSecret);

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
    CHECK(MUST(pin.try_reveal()).string_view() == kSecret);
    CHECK(nv.has_hint());
    guatiao::value hint = MUST(nv.try_hint());
    CHECK(hint.is_sensitive());
    CHECK(MUST(hint.try_reveal()).string_view() == kSecret);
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
    CHECK(MUST(r.try_reveal()).string_view() == kSecret);
    guatiao::value p = MUST(cv.try_pin());
    CHECK(p.is_sensitive() && lives_in_wiping(p.raw()));
    CHECK(MUST(p.try_reveal()).string_view() == kSecret);
    CHECK(careless_watch().held() == 0);
  }

  // Object kind with a sensitive slot.
  {
    auto box = guatiao::object<gt_vault::token_box>::make<box_impl>();
    guatiao::value sec = MUST(box.try_secret());
    CHECK(sec.is_sensitive() && lives_in_wiping(sec.raw()));
    CHECK(MUST(sec.try_reveal()).string_view() == kSecret);
  }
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
  wipe_overwrites_non_wiping_trees();
  sensitive_slots_keep_answers_in_wiping_alloc();
  schemas_and_settle_with_secrets();
  CHECK_MSG(counted().live() == 0, std::to_string(counted().live()) + " blocks left");
  return gt_test::finish("sensitive");
}
