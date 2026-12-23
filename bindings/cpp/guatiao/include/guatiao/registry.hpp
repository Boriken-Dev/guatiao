// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// guatiao for C++: a host's registry of libraries — loading, scanning,
// sources and refresh(), ranking, retiring and unloading — and the
// instances a provider builds from a configuration. Part of
// <guatiao/guatiao.hpp>.

#ifndef GUATIAO_REGISTRY_HPP
#define GUATIAO_REGISTRY_HPP

#include <guatiao/value.hpp>

#include <functional>

namespace guatiao {
inline namespace GUATIAO_ABI {

class registry;
class library;

namespace detail {
template <library (*Make)(), class Here>
const guatiao_library_info* library_entry(const guatiao_host_info* host) noexcept;
/// The key of a library this program registers itself.
struct registered_here {};
}  // namespace detail

/// Rules a scan applies to what each library declares before it is
/// mapped, one `[!]KEY=VALUE` each: `rules({"kind=greeter"})`.
inline std::string rules(std::initializer_list<std::string_view> each) {
  std::string out;
  for (std::string_view r : each) {
    if (!out.empty()) out.push_back('\n');
    out.append(r.data(), r.size());
  }
  return out;
}

namespace detail {

/// The value a registry call wrote, or its status.
inline result<value> answered(guatiao_status s, guatiao_value& out, const char* why) {
  if (s != GUATIAO_OK) {
    guatiao_value_free(&out);
    return error_of(s, why);
  }
  return value::adopt(out);
}

/// Releases a provider error's words when it goes, whatever happened
/// before: copying them can throw.
struct words_guard {
  guatiao_provider_error& err;
  ~words_guard() { release_string(err.message); }
};

/// A provider's words in a guatiao_provider_error, taken and released.
inline std::string take_message(guatiao_provider_error& err) {
  words_guard g{err};
  return std::string(text(err.message));
}

}  // namespace detail

/// One provider instance a registry built from a configuration: its
/// provider's `ctx` for calls on it. Destroyed through the provider that
/// built it, even after its library was retired or refreshed; it keeps
/// that library open until then. Move-only, and closed before its
/// registry is freed.
class instance {
 public:
  instance() noexcept = default;
  instance(instance&& o) noexcept : reg_(o.reg_), key_(std::move(o.key_)), ctx_(o.ctx_), alloc_(o.alloc_) {
    o.ctx_ = nullptr;
  }
  instance& operator=(instance&& o) noexcept {
    if (this != &o) {
      close();
      reg_ = o.reg_;
      key_ = std::move(o.key_);
      ctx_ = o.ctx_;
      alloc_ = o.alloc_;
      o.ctx_ = nullptr;
    }
    return *this;
  }
  instance(const instance&) = delete;
  instance& operator=(const instance&) = delete;
  ~instance() { close(); }

  /// Destroys the instance now; later calls through it are refused.
  void close() noexcept {
    if (ctx_ && reg_) guatiao_registry_provider_destroy(reg_, detail::str(key_), ctx_);
    ctx_ = nullptr;
  }
  explicit operator bool() const noexcept { return ctx_ != nullptr; }
  void* ctx() const noexcept { return ctx_; }
  const std::string& key() const noexcept { return key_; }
  const guatiao_registry* registry_handle() const noexcept { return reg_; }
  /// The allocator its registry builds answers in.
  const guatiao_alloc* alloc() const noexcept { return alloc_; }

 private:
  friend class registry;
  instance(const guatiao_registry* reg, std::string key, void* ctx, const guatiao_alloc* alloc)
      : reg_(reg), key_(std::move(key)), ctx_(ctx), alloc_(alloc) {}
  const guatiao_registry* reg_ = nullptr;
  std::string key_;
  void* ctx_ = nullptr;
  const guatiao_alloc* alloc_ = nullptr;
};

/// Where Windows finds the libraries a file a registry opens imports
/// (`guatiao_registry_set_import_search`). Unix ignores it: a library's
/// own `RUNPATH` (`$ORIGIN` for its directory) and `LD_LIBRARY_PATH`
/// decide there.
enum class import_search : std::uint32_t {
  /// Beside the file, beside the host's executable, in the system
  /// directory and in directories the process added; not the current
  /// directory or `PATH`. The default.
  library = GUATIAO_IMPORT_SEARCH_LIBRARY,
  /// Those first; a library the file imports itself that they leave
  /// missing is then looked for in a source file's `import_dirs`, the
  /// Windows directory, the current directory and `PATH`, and mapped from
  /// there. Everything else it imports is found as under `library`.
  path = GUATIAO_IMPORT_SEARCH_PATH,
};

/// Why a file is shown to a registry's check
/// (`guatiao_checked`'s `role`).
enum class verify_role : std::uint32_t {
  /// A library the registry maps.
  library = GUATIAO_ROLE_LIBRARY,
  /// A source file.
  source = GUATIAO_ROLE_SOURCE,
  /// A library a file imports that the registry maps first on Windows.
  import = GUATIAO_ROLE_IMPORT,
  /// One of a library's own files a source reads.
  file = GUATIAO_ROLE_FILE,
};

/// Where a verified file is mapped from (`guatiao_verify`'s `placement`).
enum class verify_placement : std::uint32_t {
  /// The file itself, held so nothing replaces it.
  held = GUATIAO_PLACEMENT_HELD,
  /// A copy of the checked bytes, kept in `verify_options::dir`.
  copy = GUATIAO_PLACEMENT_COPY,
};

/// What a host lets a verified load do without rather than refuse
/// (`guatiao_verify`'s `allow`); a load that did says so in its report's
/// `"allowances"`. Combine with `|`.
enum class allowance : std::uint32_t {
  none = 0,
  /// A copy directory another user can write.
  shared_copy_dir = GUATIAO_VERIFY_ALLOW_SHARED_COPY_DIR,
  /// A file another handle has open for writing.
  unheld = GUATIAO_VERIFY_ALLOW_UNHELD,
  /// A copy reopened by its path.
  copy_by_path = GUATIAO_VERIFY_ALLOW_COPY_BY_PATH,
  /// A scanned file whose declaration changed inside the check.
  changed_declaration = GUATIAO_VERIFY_ALLOW_CHANGED_DECLARATION,
};

constexpr allowance operator|(allowance a, allowance b) noexcept {
  return static_cast<allowance>(static_cast<std::uint32_t>(a) | static_cast<std::uint32_t>(b));
}

/// What a check is shown: the file's path, exactly the bytes that will be
/// mapped or interpreted, and their SHA-256. Valid for the call.
struct checked_file {
  verify_role role;
  std::string_view path;
  /// The file's bytes: `size` of them at `data`.
  const std::uint8_t* data;
  std::size_t size;
  /// The 32 bytes of the SHA-256 of the file.
  const std::uint8_t* sha256;

  /// `"sha256:"` and the hex of `sha256`, as a load report names it.
  std::string digest() const {
    static const char hex[] = "0123456789abcdef";
    std::string out = "sha256:";
    for (int i = 0; i < 32; ++i) {
      out.push_back(hex[sha256[i] >> 4]);
      out.push_back(hex[sha256[i] & 15]);
    }
    return out;
  }
};

/// A host's check: answer `{}` to accept the file, or an `error` (usually
/// `status::refused` with the check's words) to refuse it; nothing of a
/// refused file is mapped or run. It may run on any thread, two at once: a
/// script source reads its library's files on its engine's own thread, a
/// provider call may load on its caller's. What it captures must outlive
/// the setting, which the core releases after the last check, possibly
/// after `try_set_verify`'s replacement or the registry's destructor
/// returned. A call on its own registry from inside is answered
/// `status::busy`. A check that throws refuses.
using verify_check = std::function<result<void>(const checked_file&)>;

/// How a registry's verified loading is placed and what it allows.
struct verify_options {
  verify_placement placement = verify_placement::held;
  allowance allow = allowance::none;
  /// The copy directory, for `verify_placement::copy`.
  std::string dir;
};

namespace detail {

/// What one `try_set_verify` leaves in the core: the check, freed when the
/// core releases the setting.
struct verifying {
  verify_check check;
};

inline guatiao_status run_check(void* ctx, const guatiao_checked* c, guatiao_provider_error* err) noexcept {
  auto refuse = [&](guatiao_status s, std::string_view why) {
    if (err) {
      err->status = s;
      if (!make_string(default_alloc(), why, err->message)) err->message = guatiao_string{};
    }
    return s;
  };
#if GUATIAO_EXCEPTIONS
  try {
#endif
    checked_file seen{static_cast<verify_role>(c->role),
                      std::string_view(reinterpret_cast<const char*>(c->path.ptr), c->path.len), c->bytes, c->len,
                      c->sha256};
    result<void> answer = static_cast<verifying*>(ctx)->check(seen);
    if (answer.ok()) return GUATIAO_OK;
    guatiao_status s = static_cast<guatiao_status>(answer.error().code());
    return refuse(s == GUATIAO_OK ? GUATIAO_ERR_REFUSED : s, answer.error().message());
#if GUATIAO_EXCEPTIONS
  } catch (const std::exception& e) {
    return refuse(GUATIAO_ERR_REFUSED, e.what());
  } catch (...) {
    return refuse(GUATIAO_ERR_REFUSED, "the check threw");
  }
#endif
}

inline void release_check(void* ctx) noexcept { delete static_cast<verifying*>(ctx); }

}  // namespace detail

/// A host's registry: the libraries it loaded or registered, the sources
/// it keeps, and what they offer. Every answer that is data is a `value`
/// built in the registry's allocator. Not safe to use from two threads at
/// once; a provider reached through it may be called from any. Move-only.
/// Freeing it unmaps nothing.
class registry {
 public:
  /// A registry introducing its host as `id`/`version`; `alloc` is offered
  /// to every library and builds every answer.
  static result<registry> try_open(std::string_view id, std::string_view version,
                                   const guatiao_alloc* alloc = default_alloc()) {
    guatiao_registry* r = guatiao_registry_new(detail::str(id), detail::str(version), alloc);
    if (!r) return detail::error_of(GUATIAO_ERR_BAD_VALUE, "the registry was refused: an id, a version or an allocator");
    return registry(r, alloc);
  }
#if GUATIAO_EXCEPTIONS
  registry(std::string_view id, std::string_view version, const guatiao_alloc* alloc = default_alloc())
      : registry(try_open(id, version, alloc).value()) {}
#endif
  registry(registry&& o) noexcept : r_(o.r_), alloc_(o.alloc_) { o.r_ = nullptr; }
  registry& operator=(registry&& o) noexcept {
    if (this != &o) {
      guatiao_registry_free(r_);
      r_ = o.r_;
      alloc_ = o.alloc_;
      o.r_ = nullptr;
    }
    return *this;
  }
  registry(const registry&) = delete;
  registry& operator=(const registry&) = delete;
  ~registry() { guatiao_registry_free(r_); }

  guatiao_registry* raw() const noexcept { return r_; }
  const guatiao_alloc* alloc() const noexcept { return alloc_; }
  /// How this registry introduces itself to a library: a block alive for
  /// the process.
  const guatiao_host_info* host() const noexcept { return guatiao_registry_host(r_); }

  // ---- loading -----------------------------------------------------------

  /// Maps one file and loads it: `{"loaded": ...}`, `{"skipped": why, ...}`
  /// or `{"failed": message}`. Mapping runs the file's static
  /// initialisers: name files you are willing to run.
  result<value> try_load_file(std::string_view path) {
    guatiao_value out = detail::blank();
    return detail::answered(guatiao_registry_load_file(r_, detail::str(path), alloc_, &out), out, "not loaded");
  }
  /// Registers a library this program links, through its entry point.
  result<value> try_register_entry(std::string_view name,
                                   const guatiao_library_info* (*entry)(const guatiao_host_info*)) {
    guatiao_value out = detail::blank();
    return detail::answered(guatiao_registry_register_entry(r_, detail::str(name), entry, alloc_, &out), out,
                            "not registered");
  }
  /// Registers a C++ library this program carries: `Make` is the function
  /// answering it (as GUATIAO_LIBRARY takes it). Needs
  /// <guatiao/library.hpp>.
  template <library (*Make)()>
  result<value> try_register_library(std::string_view name) {
    return try_register_entry(name, &detail::library_entry<Make, detail::registered_here>);
  }
  /// Scans a directory, mapping only files whose declarations pass
  /// `rules` (`rules({...})`): `{"loaded": [path], "skipped": [...],
  /// "failed": [...]}`.
  result<value> try_scan_dir(std::string_view dir, std::string_view scan_rules = {}, bool descending = false) {
    guatiao_value out = detail::blank();
    return detail::answered(
        guatiao_registry_scan_dir_rules(r_, detail::str(dir), descending, detail::str(scan_rules), alloc_, &out), out,
        "not scanned");
  }
  /// Walks a search path (`;` on Windows, `:` elsewhere) under `rules`.
  result<value> try_scan_path(std::string_view spec, std::string_view scan_rules = {}, bool descending = false) {
    guatiao_value out = detail::blank();
    return detail::answered(
        guatiao_registry_scan_path(r_, detail::str(spec), descending, detail::str(scan_rules), alloc_, &out), out,
        "not scanned");
  }

  // ---- sources ----------------------------------------------------------

  /// Watches a directory: each `refresh()` loads what appeared, retires
  /// what vanished, reloads what changed.
  result<void> try_watch_dir(std::string_view dir, std::string_view scan_rules = {}) {
    return detail::check(guatiao_registry_watch_dir(r_, detail::str(dir), detail::str(scan_rules)));
  }
  /// Maps a file exporting `guatiao_source` (a bridge to another language)
  /// and adds the source it answers for `config` (a map); kept for the
  /// registry's life. A refusal carries the source's words.
  result<void> try_add_source_file(std::string_view path, view config = {}) {
    guatiao_provider_error err{};
    guatiao_status s = guatiao_registry_add_source_file(r_, detail::str(path), config.raw(), &err);
    std::string m = detail::take_message(err);
    if (s != GUATIAO_OK) return detail::error_of(s, m.empty() ? "the source was refused" : m);
    return {};
  }
  /// What a source file accepts as its configuration: a JSON Schema read
  /// as data from the file, with this registry's `import_dirs` added.
  /// Nothing is mapped or run. `not_found` when the file cannot be read,
  /// `wrong_kind` when it is no source, `bad_value` for a declaration that
  /// cannot be used; the error carries the words.
  result<value> try_source_file_settings(std::string_view path) const {
    guatiao_value out = detail::blank();
    guatiao_provider_error err{};
    guatiao_status s = guatiao_registry_source_file_settings(r_, detail::str(path), alloc_, &out, &err);
    std::string m = detail::take_message(err);
    if (s != GUATIAO_OK) {
      guatiao_value_free(&out);
      return detail::error_of(s, m.empty() ? "the settings could not be read" : m);
    }
    return value::adopt(out);
  }
  /// Adds a source this program links: a table whose slots and `ctx` live
  /// as long as the registry.
  result<void> try_add_source(std::string_view name, const guatiao_source_info* source) {
    guatiao_provider_error err{};
    guatiao_status s = guatiao_registry_add_source(r_, detail::str(name), source, &err);
    std::string m = detail::take_message(err);
    if (s != GUATIAO_OK) return detail::error_of(s, m.empty() ? "the source was refused" : m);
    return {};
  }
  /// Asks every source and watched directory what it serves now and makes
  /// the registry agree: `{"loaded", "retired", "skipped", "refused"}`, and
  /// `"notes"` (`{"source", "subject", "text", "detail"}` each) only when a
  /// source said something worth showing, each note the first refresh its
  /// source answers it.
  /// Refusals are part of the answer, never a failed call.
  result<value> try_refresh() {
    guatiao_value out = detail::blank();
    return detail::answered(guatiao_registry_refresh(r_, alloc_, &out), out, "not refreshed");
  }

  // ---- what is loaded ---------------------------------------------------

  result<value> try_libraries() const {
    guatiao_value out = detail::blank();
    return detail::answered(guatiao_registry_libraries(r_, alloc_, &out), out, "no answer");
  }
  /// Every provider serving `kind`, best first (every provider when
  /// `kind` is empty): a list of maps.
  result<value> try_providers(std::string_view kind = {}) const {
    guatiao_value out = detail::blank();
    return detail::answered(guatiao_registry_providers(r_, detail::str(kind), alloc_, &out), out, "no answer");
  }
  /// Every provider of every loaded library, best first, with what a
  /// settings screen shows about each, and none of them built: a list of
  /// maps holding what `providers` does, plus `available` (asked now) and
  /// `reason` when it cannot run, `config` (its schema) and `meta` when it
  /// declares them, `library_key`, `library_version`, and `digest`
  /// (`"sha256:"` and the hex of the file its library was mapped from, while
  /// it is still that file, unchanged; absent for a library from no file) or
  /// `digest_error` saying why not. The first call reads each library file in
  /// full. `guatiao::intake::try_provider_form(entry["config"], entry["meta"])`
  /// answers the form to show an entry with.
  result<value> try_catalog() const {
    guatiao_value out = detail::blank();
    return detail::answered(guatiao_registry_catalog(r_, alloc_, &out), out, "no answer");
  }
  /// One provider by the key it is filed under; NOT_FOUND for none.
  result<value> try_provider(std::string_view key) const {
    guatiao_value out = detail::blank();
    return detail::answered(guatiao_registry_provider(r_, detail::str(key), alloc_, &out), out, "no such provider");
  }
  /// The providers serving `kind` that can run here now, best first.
  result<value> try_available(std::string_view kind) const {
    guatiao_value out = detail::blank();
    return detail::answered(guatiao_registry_available(r_, detail::str(kind), alloc_, &out), out, "no answer");
  }
  /// Why nothing can serve `kind`: `{"available": bool, "why", ...}`.
  result<value> try_why_not(std::string_view kind) const {
    guatiao_value out = detail::blank();
    return detail::answered(guatiao_registry_why_not(r_, detail::str(kind), alloc_, &out), out, "no answer");
  }
  /// The best provider serving `kind` that can run here; NOT_FOUND for none.
  result<value> try_best(std::string_view kind) const {
    guatiao_value out = detail::blank();
    return detail::answered(guatiao_registry_best(r_, detail::str(kind), alloc_, &out), out, "nothing serves it");
  }
  /// Nothing when the provider can run here (or no provider has `key`),
  /// else why not. Asked every time, never cached.
  std::optional<std::string> provider_unavailable(std::string_view key) const {
    guatiao_str why{nullptr, 0};
    if (guatiao_registry_provider_available(r_, detail::str(key), &why)) return std::nullopt;
    return std::string(detail::text(why));
  }
  /// A provider's configuration schema, borrowed from the registry until
  /// its library is retired; absent when it declares none.
  view provider_config(std::string_view key) const noexcept {
    return view(guatiao_registry_provider_config(r_, detail::str(key)));
  }
  /// A copy of a provider's `meta`; ABSENT when it declares none.
  result<value> try_provider_meta(std::string_view key) const {
    guatiao_value out = detail::blank();
    return detail::answered(guatiao_registry_provider_meta(r_, detail::str(key), alloc_, &out), out,
                            "no such provider");
  }
  /// The table a provider speaks `kind` through and the size it was
  /// compiled at; a null table when it does not.
  std::pair<const void*, std::size_t> provider_table(std::string_view key, std::string_view kind) const noexcept {
    std::size_t size = 0;
    const void* t = guatiao_registry_provider_table(r_, detail::str(key), detail::str(kind), &size);
    return {t, t ? size : 0};
  }
  /// The `ctx` every slot of the provider's tables takes.
  void* provider_ctx(std::string_view key) const noexcept { return guatiao_registry_provider_ctx(r_, detail::str(key)); }

  // ---- ranking and keys -------------------------------------------------

  result<void> try_set_priority(std::string_view id, std::int32_t priority) {
    return detail::check(guatiao_registry_set_priority(r_, detail::str(id), priority));
  }
  std::int32_t priority(std::string_view id) const noexcept { return guatiao_registry_priority(r_, detail::str(id)); }
  /// Where the files this registry opens from now on have their imports
  /// found; `import_search::library` unless set.
  result<void> try_set_import_search(guatiao::import_search search) {
    return detail::check(guatiao_registry_set_import_search(r_, static_cast<std::uint32_t>(search)));
  }
  guatiao::import_search import_search() const noexcept {
    return static_cast<guatiao::import_search>(guatiao_registry_import_search(r_));
  }
  /// Shows every file this registry opens from now on to `check` before
  /// any of it is mapped or run: `load_file`, a scan, a watched directory
  /// and a source file (`verify_role::library` and `source`; `import` for a
  /// library a file imports, `file` for a source's own file). A refused
  /// file maps nothing and its load's report is `{"failed", "digest"}`; an
  /// accepted library's carries `"verified": {"digest", "allowances",
  /// "copy"}`. `status::bad_value` for an unknown placement or `allow` bit,
  /// or a copy with no `dir`; `status::unsupported` for a placement this
  /// platform lacks. The check is freed when the setting is replaced,
  /// cleared or the registry is freed; a refused setting changes nothing.
  result<void> try_set_verify(verify_check check, verify_options options = {}) {
    if (!check) return detail::error_of(GUATIAO_ERR_NULL, "a verified loading needs a check");
    auto state = std::make_unique<detail::verifying>(detail::verifying{std::move(check)});
    guatiao_verify v{};
    v.struct_size = static_cast<std::uint32_t>(sizeof v);
    v.placement = static_cast<std::uint32_t>(options.placement);
    v.allow = static_cast<std::uint32_t>(options.allow);
    v.dir = detail::str(options.dir);
    v.ctx = state.get();
    v.check = &detail::run_check;
    v.release = &detail::release_check;
    result<void> done = detail::check(guatiao_registry_set_verify(r_, &v));
    if (done.ok()) (void)state.release();  // the core holds it now
    return done;
  }
  /// Stops checking.
  result<void> try_clear_verify() { return detail::check(guatiao_registry_set_verify(r_, nullptr)); }
  /// Files providers under `key_template` (`%id`, `%version`, `%name`,
  /// `%library`, `%source`) instead of `%id`.
  result<void> try_keyed_by(std::string_view key_template) {
    return detail::check(guatiao_registry_keyed_by(r_, detail::str(key_template)));
  }
  result<void> try_libraries_keyed_by(std::string_view key_template) {
    return detail::check(guatiao_registry_libraries_keyed_by(r_, detail::str(key_template)));
  }

  // ---- instances --------------------------------------------------------

  /// Builds an instance of the provider filed under `key` from `config`,
  /// checked against its schema first (BAD_VALUE naming the field).
  /// NOT_FOUND for no such provider, NULL for one that builds none.
  result<instance> try_create(std::string_view key, view config) {
    std::string held(key);  // copied first: nothing can throw once the instance exists
    void* out = nullptr;
    guatiao_provider_error err{};
    guatiao_status s = guatiao_registry_provider_create(r_, detail::str(key), config.raw(), &out, &err);
    std::string m = detail::take_message(err);
    if (s != GUATIAO_OK) return detail::error_of(s, m.empty() ? "no instance was built" : m);
    return instance(r_, std::move(held), out, alloc_);
  }

  // ---- leaving ----------------------------------------------------------

  /// Takes a LIBRARY (by its library key) out and leaves it mapped until
  /// nothing uses it. No table or ctx taken from it is used once closed.
  result<void> try_retire(std::string_view library_key) {
    return detail::check(guatiao_registry_retire(r_, detail::str(library_key)));
  }
  /// Takes a library out and unmaps it: BUSY while something it handed out
  /// lives, UNSUPPORTED with no `unload` slot, WRONG_KIND for one this
  /// program links.
  result<void> try_unload(std::string_view library_key) {
    return detail::check(guatiao_registry_unload(r_, detail::str(library_key)));
  }
  /// `unload` past a lease still held, a missing slot and a slot answering
  /// BUSY: the caller's word that nothing from the library is alive.
  result<void> try_unload_unchecked(std::string_view library_key) {
    return detail::check(guatiao_registry_unload_unchecked(r_, detail::str(library_key)));
  }
  /// Closes every retired library nothing uses: their keys, a list.
  result<value> try_collect() {
    guatiao_value out = detail::blank();
    return detail::answered(guatiao_registry_collect(r_, alloc_, &out), out, "not collected");
  }

#if GUATIAO_EXCEPTIONS
  value load_file(std::string_view path) { return try_load_file(path).value(); }
  value register_entry(std::string_view name, const guatiao_library_info* (*entry)(const guatiao_host_info*)) {
    return try_register_entry(name, entry).value();
  }
  template <library (*Make)()>
  value register_library(std::string_view name) {
    return try_register_library<Make>(name).value();
  }
  value scan_dir(std::string_view dir, std::string_view scan_rules = {}, bool descending = false) {
    return try_scan_dir(dir, scan_rules, descending).value();
  }
  value scan_path(std::string_view spec, std::string_view scan_rules = {}, bool descending = false) {
    return try_scan_path(spec, scan_rules, descending).value();
  }
  void watch_dir(std::string_view dir, std::string_view scan_rules = {}) { try_watch_dir(dir, scan_rules).value(); }
  value source_file_settings(std::string_view path) const { return try_source_file_settings(path).value(); }
  void add_source_file(std::string_view path, view config = {}) { try_add_source_file(path, config).value(); }
  void add_source(std::string_view name, const guatiao_source_info* source) { try_add_source(name, source).value(); }
  value refresh() { return try_refresh().value(); }
  value libraries() const { return try_libraries().value(); }
  value providers(std::string_view kind = {}) const { return try_providers(kind).value(); }
  value catalog() const { return try_catalog().value(); }
  value provider(std::string_view key) const { return try_provider(key).value(); }
  value available(std::string_view kind) const { return try_available(kind).value(); }
  value why_not(std::string_view kind) const { return try_why_not(kind).value(); }
  value best(std::string_view kind) const { return try_best(kind).value(); }
  value provider_meta(std::string_view key) const { return try_provider_meta(key).value(); }
  void set_priority(std::string_view id, std::int32_t priority) { try_set_priority(id, priority).value(); }
  void set_import_search(guatiao::import_search search) { try_set_import_search(search).value(); }
  void set_verify(verify_check check, verify_options options = {}) {
    try_set_verify(std::move(check), std::move(options)).value();
  }
  void clear_verify() { try_clear_verify().value(); }
  void keyed_by(std::string_view key_template) { try_keyed_by(key_template).value(); }
  void libraries_keyed_by(std::string_view key_template) { try_libraries_keyed_by(key_template).value(); }
  instance create(std::string_view key, view config) { return try_create(key, config).value(); }
  void retire(std::string_view library_key) { try_retire(library_key).value(); }
  void unload(std::string_view library_key) { try_unload(library_key).value(); }
  void unload_unchecked(std::string_view library_key) { try_unload_unchecked(library_key).value(); }
  value collect() { return try_collect().value(); }
#endif

 private:
  registry(guatiao_registry* r, const guatiao_alloc* alloc) noexcept : r_(r), alloc_(alloc) {}
  guatiao_registry* r_ = nullptr;
  const guatiao_alloc* alloc_ = nullptr;
};

}  // namespace GUATIAO_ABI
}  // namespace guatiao

#endif  // GUATIAO_REGISTRY_HPP
