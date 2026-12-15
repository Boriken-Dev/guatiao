// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A registry's verified loading from C++: a check over the exact bytes,
// refusing and accepting, with the race probe. Through the `try_` forms
// only, so it runs with exceptions on and off.

#include <guatiao/guatiao.hpp>

#include <chrono>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <iterator>
#include <memory>
#include <mutex>
#include <string>
#include <string_view>
#include <thread>
#include <utility>
#include <vector>

#include "support/harness.hpp"

namespace {

namespace fs = std::filesystem;

std::vector<std::uint8_t> bytes_of(const fs::path& path) {
  std::ifstream in(path, std::ios::binary);
  return {std::istreambuf_iterator<char>(in), std::istreambuf_iterator<char>()};
}

void write_bytes(const fs::path& path, const std::vector<std::uint8_t>& bytes) {
  std::ofstream out(path, std::ios::binary | std::ios::trunc);
  out.write(reinterpret_cast<const char*>(bytes.data()), static_cast<std::streamsize>(bytes.size()));
}

/// The ids whose initialiser ran, in order: the marker file's words.
std::vector<std::string> ran() {
  std::vector<std::string> out;
  std::ifstream in(GUATIAO_VERIFY_MARKER);
  for (std::string word; in >> word;) out.push_back(word);
  return out;
}

fs::path fresh_dir(const char* what) {
  static int n = 0;
  fs::path dir = fs::temp_directory_path() /
                 (std::string("guatiao-cpp-verify-") + what + "-" +
                  std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()) + "-" +
                  std::to_string(++n));
  fs::create_directories(dir);
  return dir;
}

/// `from` copied to `dir/name`, a library of a name of its own.
fs::path copied(const fs::path& from, const fs::path& dir, const char* name) {
  fs::path to = dir / (std::string(name) + from.extension().string());
  fs::copy_file(from, to);
  return to;
}

struct remove_on_exit {
  fs::path dir;
  ~remove_on_exit() {
    std::error_code ec;
    fs::remove_all(dir, ec);
    fs::remove(GUATIAO_VERIFY_MARKER, ec);
  }
};

std::string text_of(const guatiao::value& v, const char* key) {
  return std::string(v[key].string_or(""));
}

void a_refusing_check_over_the_c_greeter_loads_nothing() {
  fs::path dir = fresh_dir("refuse");
  remove_on_exit cleanup{dir};
  fs::path file = copied(GUATIAO_VERIFY_GREETER, dir, "cpp_verify_greeter");
  std::vector<std::uint8_t> original = bytes_of(file);
  int calls = 0;
  bool bytes_match = false;
  guatiao::verify_role role = guatiao::verify_role::file;
  std::string digest;
  guatiao::registry reg = MUST(guatiao::registry::try_open("verify-refuse", "1.0"));
  MUST(reg.try_set_verify([&](const guatiao::checked_file& c) -> guatiao::result<void> {
    ++calls;
    role = c.role;
    digest = c.digest();
    bytes_match = c.size == original.size() && std::equal(original.begin(), original.end(), c.data);
    return guatiao::error(guatiao::status::refused, "the greeter is not pinned");
  }));
  guatiao::value report = MUST(reg.try_load_file(file.string()));
  CHECK(text_of(report, "failed").find("the greeter is not pinned") != std::string::npos);
  CHECK(text_of(report, "digest") == digest && digest.rfind("sha256:", 0) == 0);
  CHECK(calls == 1 && role == guatiao::verify_role::library && bytes_match);
  CHECK(MUST(reg.try_libraries()).size() == 0);
}

void an_accepting_check_over_the_c_greeter_loads_it_and_the_report_says_so() {
  fs::path dir = fresh_dir("accept");
  remove_on_exit cleanup{dir};
  fs::path file = copied(GUATIAO_VERIFY_GREETER, dir, "cpp_verify_greeter");
  guatiao::registry reg = MUST(guatiao::registry::try_open("verify-accept", "1.0"));
  std::string seen;
  MUST(reg.try_set_verify([&](const guatiao::checked_file& c) -> guatiao::result<void> {
    seen = c.digest();
    return {};
  }));
  guatiao::value report = MUST(reg.try_load_file(file.string()));
  guatiao::view verified = report["loaded"]["verified"];
  CHECK(verified["digest"].string_or("") == seen);
  CHECK(verified["allowances"].size() == 0);
  CHECK(MUST(reg.try_providers("greeter")).size() > 0);
}

void the_race_probe_the_check_replaces_the_file_and_the_checked_bytes_map() {
  fs::path dir = fresh_dir("race");
  remove_on_exit cleanup{dir};
  std::error_code ec;
  fs::remove(GUATIAO_VERIFY_MARKER, ec);
  fs::path library = copied(GUATIAO_VERIFY_CHECKED, dir, "library");
  std::vector<std::uint8_t> checked_bytes = bytes_of(library);
  std::vector<std::uint8_t> replacement = bytes_of(GUATIAO_VERIFY_SWAPPED);
  guatiao::registry reg = MUST(guatiao::registry::try_open("verify-race", "1.0"));
  guatiao::verify_options options;
  options.placement = guatiao::verify_placement::copy;
  options.dir = (dir / "copies").string();
  MUST(reg.try_set_verify(
      [&](const guatiao::checked_file& c) -> guatiao::result<void> {
        // A copy is never held, so the swap succeeds on every platform.
        write_bytes(std::string(c.path), replacement);
        return {};
      },
      options));
  guatiao::value report = MUST(reg.try_load_file(library.string()));
  guatiao::view loaded = report["loaded"];
  CHECK_MSG(loaded["id"].string_or("") == "verified_checked", "the checked library mapped");
  CHECK(bytes_of(fs::path(std::string(loaded["verified"]["copy"].string_or("")))) == checked_bytes);
  CHECK(bytes_of(library) == replacement);
  CHECK(ran() == std::vector<std::string>{"verified_checked"});
}

void the_same_swap_without_a_check_maps_the_replacement() {
  fs::path dir = fresh_dir("control");
  remove_on_exit cleanup{dir};
  std::error_code ec;
  fs::remove(GUATIAO_VERIFY_MARKER, ec);
  fs::path library = copied(GUATIAO_VERIFY_CHECKED, dir, "library");
  write_bytes(library, bytes_of(GUATIAO_VERIFY_SWAPPED));
  guatiao::registry reg = MUST(guatiao::registry::try_open("verify-control", "1.0"));
  guatiao::value report = MUST(reg.try_load_file(library.string()));
  CHECK(report["loaded"]["id"].string_or("") == "verified_swapped");
  CHECK(!report["loaded"].contains("verified"));
  CHECK(ran() == std::vector<std::string>{"verified_swapped"});
}

void a_refused_library_never_runs_and_an_accepted_one_does() {
  fs::path dir = fresh_dir("marker");
  remove_on_exit cleanup{dir};
  std::error_code ec;
  fs::remove(GUATIAO_VERIFY_MARKER, ec);
  fs::path library = copied(GUATIAO_VERIFY_CHECKED, dir, "library");
  guatiao::registry reg = MUST(guatiao::registry::try_open("verify-marker", "1.0"));
  MUST(reg.try_set_verify([](const guatiao::checked_file&) -> guatiao::result<void> {
    return guatiao::error(guatiao::status::bad_value, "bad bytes");
  }));
  guatiao::value report = MUST(reg.try_load_file(library.string()));
  CHECK(text_of(report, "failed").find("bad bytes") != std::string::npos);
  CHECK(ran().empty());
  MUST(reg.try_set_verify([](const guatiao::checked_file&) -> guatiao::result<void> { return {}; }));
  report = MUST(reg.try_load_file(library.string()));
  CHECK(report["loaded"]["id"].string_or("") == "verified_checked");
  CHECK(ran() == std::vector<std::string>{"verified_checked"});
  MUST(reg.try_clear_verify());
}

void a_setting_the_core_cannot_take_is_refused_and_changes_nothing() {
  guatiao::registry reg = MUST(guatiao::registry::try_open("verify-bad", "1.0"));
  auto accept = [](const guatiao::checked_file&) -> guatiao::result<void> { return {}; };
  guatiao::verify_options unknown;
  unknown.allow = static_cast<guatiao::allowance>(64);
  CHECK(reg.try_set_verify(accept, unknown).code() == guatiao::status::bad_value);
  guatiao::verify_options no_dir;
  no_dir.placement = guatiao::verify_placement::copy;
  CHECK(reg.try_set_verify(accept, no_dir).code() == guatiao::status::bad_value);
  guatiao::verify_options bad_placement;
  bad_placement.placement = static_cast<guatiao::verify_placement>(2);
  CHECK(reg.try_set_verify(accept, bad_placement).code() == guatiao::status::bad_value);
  CHECK(reg.try_set_verify(nullptr).code() == guatiao::status::null);
}

void releasing_the_registry_frees_the_callback_state() {
  auto first = std::make_shared<int>(0);
  auto second = std::make_shared<int>(0);
  {
    guatiao::registry reg = MUST(guatiao::registry::try_open("verify-release", "1.0"));
    MUST(reg.try_set_verify([first](const guatiao::checked_file&) -> guatiao::result<void> { return {}; }));
    CHECK(first.use_count() == 2);
    MUST(reg.try_set_verify([second](const guatiao::checked_file&) -> guatiao::result<void> { return {}; }));
    CHECK_MSG(first.use_count() == 1, "replacing the setting freed the first check");
    CHECK(second.use_count() == 2);
  }
  CHECK_MSG(second.use_count() == 1, "freeing the registry freed the second check");
}

/// The Rhai source a test adds: GUATIAO_RHAI_SOURCE, else the debug build
/// in its own workspace; empty when neither exists.
std::string rhai_source() {
  if (const char* named = std::getenv("GUATIAO_RHAI_SOURCE"); named && *named) return named;
  fs::path built = fs::path(GUATIAO_REPO) / "crates" / "guatiao-source-rhai" / "target" / "debug" /
                   (std::string(GUATIAO_SHARED_PREFIX) + "guatiao_source_rhai" + GUATIAO_SHARED_SUFFIX);
  return fs::exists(built) ? built.string() : std::string();
}

/// A script source reads its library's script on its engine's own thread,
/// and the check runs there: it is called off the host's thread and its
/// answer is obeyed both ways.
void a_check_is_called_on_the_engines_own_thread_and_its_answer_holds() {
  std::string source = rhai_source();
  if (source.empty()) {
    gt_test::skip("the Rhai source is not built (GUATIAO_RHAI_SOURCE, or cargo build --manifest-path "
                  "crates/guatiao-source-rhai/Cargo.toml)");
    return;
  }
  const std::string repo = GUATIAO_REPO;
  const std::thread::id host = std::this_thread::get_id();
  for (bool refuse : {false, true}) {
    fs::path dir = fresh_dir("rhai");
    remove_on_exit cleanup{dir};
    std::mutex mu;
    std::vector<std::pair<guatiao::verify_role, std::thread::id>> script;
    guatiao::registry reg = MUST(guatiao::registry::try_open("verify-rhai", "1.0"));
    guatiao::verify_options options;
    options.placement = guatiao::verify_placement::copy;
    options.dir = (dir / "copies").string();
    MUST(reg.try_set_verify(
        [&](const guatiao::checked_file& c) -> guatiao::result<void> {
          std::string_view path = c.path;
          bool is_script = path.size() >= 17 && path.substr(path.size() - 17) == "rhai_greeter.rhai";
          if (is_script) {
            std::lock_guard<std::mutex> lock(mu);
            script.emplace_back(c.role, std::this_thread::get_id());
          }
          if (refuse && is_script) return guatiao::error(guatiao::status::refused, "rhai_greeter.rhai is not pinned");
          return {};
        },
        options));
    guatiao::value config = MUST(guatiao::try_make(guatiao::item::map(
        {{"dirs", guatiao::item::list({repo + "/examples/rhai_provider"})},
         {"kinds", guatiao::item::list({repo + "/examples/greeter_kind/include/greeter_kind.kinds.json"})}})));
    MUST(reg.try_add_source_file(source, config));
    guatiao::value changed = MUST(reg.try_refresh());
    bool off_host = false;
    {
      std::lock_guard<std::mutex> lock(mu);
      CHECK_MSG(!script.empty(), "the check was shown the script");
      for (auto& [role, thread] : script) {
        CHECK(role == guatiao::verify_role::file);
        off_host = off_host || thread != host;
      }
    }
    CHECK_MSG(off_host, "the script was read, and checked, on the engine's thread");
    if (refuse) {
      CHECK(changed["loaded"].size() == 0);
      bool named = false;
      for (guatiao::view one : changed["refused"].as_list())
        named = named || std::string(one["why"].string_or("")).find("rhai_greeter.rhai is not pinned") != std::string::npos;
      CHECK_MSG(named, "the refusal carries the check's words");
    } else {
      CHECK(changed["loaded"].size() == 1);
      CHECK(changed["loaded"][0]["id"].string_or("") == "rhai_greeter");
    }
  }
}

/// A check calling the registry that is loading is answered busy.
void a_check_calling_its_own_registry_is_answered_busy() {
  fs::path dir = fresh_dir("busy");
  remove_on_exit cleanup{dir};
  fs::path file = copied(GUATIAO_VERIFY_GREETER, dir, "cpp_verify_busy");
  guatiao::registry reg = MUST(guatiao::registry::try_open("verify-busy", "1.0"));
  guatiao::status inner = guatiao::status::ok;
  MUST(reg.try_set_verify([&](const guatiao::checked_file&) -> guatiao::result<void> {
    inner = reg.try_libraries().code();
    return {};
  }));
  MUST(reg.try_load_file(file.string()));
  CHECK(inner == guatiao::status::busy);
}

}  // namespace

int main() {
  a_check_is_called_on_the_engines_own_thread_and_its_answer_holds();
  a_check_calling_its_own_registry_is_answered_busy();
  a_refusing_check_over_the_c_greeter_loads_nothing();
  an_accepting_check_over_the_c_greeter_loads_it_and_the_report_says_so();
  the_race_probe_the_check_replaces_the_file_and_the_checked_bytes_map();
  the_same_swap_without_a_check_maps_the_replacement();
  a_refused_library_never_runs_and_an_accepted_one_does();
  a_setting_the_core_cannot_take_is_refused_and_changes_nothing();
  releasing_the_registry_frees_the_callback_state();
  return gt_test::finish("verify");
}
