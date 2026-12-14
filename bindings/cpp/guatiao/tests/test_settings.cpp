// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// A source file's settings from C++: the schema it declares is read as
// data, a configuration that does not fit is refused before the file is
// mapped, and `weakened` lists what a configuration gives up. Through the
// `try_` forms only, so it runs with exceptions on and off.

#include <guatiao/guatiao.hpp>

#include <string>

#include "support/harness.hpp"

namespace {

using guatiao::item;

void a_source_file_answers_the_settings_it_declares() {
  guatiao::registry reg = MUST(guatiao::registry::try_open("settings", "1.0"));
  guatiao::value schema = MUST(reg.try_source_file_settings(GUATIAO_SETTINGS_SOURCE));
  CHECK(schema["properties"].contains("ids"));
  CHECK(schema["properties"].contains("import_dirs"));
  CHECK(schema["required"][0].string_or("") == "ids");
  CHECK_MSG(MUST(reg.try_libraries()).size() == 0, "nothing was mapped");
}

void a_configuration_that_does_not_fit_is_refused_in_the_words_of_the_settings() {
  guatiao::registry reg = MUST(guatiao::registry::try_open("settings", "1.0"));
  guatiao::value config = MUST(guatiao::try_make(item::map({})));
  guatiao::result<void> refused = reg.try_add_source_file(GUATIAO_SETTINGS_SOURCE, config);
  CHECK(!refused.ok());
  CHECK(refused.code() == guatiao::status::bad_value);
  CHECK(std::string(refused.error().what()).find("ids") != std::string::npos);
}

void a_file_that_is_no_source_or_is_missing_is_refused() {
  guatiao::registry reg = MUST(guatiao::registry::try_open("settings", "1.0"));
  CHECK(reg.try_source_file_settings(GUATIAO_SETTINGS_NOT_A_SOURCE).code() == guatiao::status::wrong_kind);
  CHECK(reg.try_source_file_settings(std::string(GUATIAO_SETTINGS_SOURCE) + ".missing").code() ==
        guatiao::status::not_found);
}

void weakened_lists_the_settings_that_give_up_a_protection() {
  guatiao::value schema = MUST(guatiao::try_make(item::map(
      {{"type", "object"},
       {"properties",
        item::map({{"loose", item::map({{"type", "boolean"},
                                        {"x-weakens", item::map({{"text", "checks are skipped"},
                                                                 {"when", item::map({{"const", true}})}})}})}})}})));
  guatiao::value on = MUST(guatiao::try_make(item::map({{"loose", true}})));
  guatiao::value off = MUST(guatiao::try_make(item::map({{"loose", false}})));
  guatiao::value found = MUST(guatiao::try_weakened(schema, on));
  CHECK(found.size() == 1);
  CHECK(found[0]["key"].string_or("") == "loose");
  CHECK(found[0]["text"].string_or("") == "checks are skipped");
  CHECK(MUST(guatiao::try_weakened(schema, off)).size() == 0);
}

}  // namespace

int main() {
  a_source_file_answers_the_settings_it_declares();
  a_configuration_that_does_not_fit_is_refused_in_the_words_of_the_settings();
  a_file_that_is_no_source_or_is_missing_is_refused();
  weakened_lists_the_settings_that_give_up_a_protection();
  return gt_test::finish("settings");
}
