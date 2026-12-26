# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# NULL given for a value a slot borrows: a "value" argument's NULL is a
# null value, what an Option<T> argument of a Rust kind reads as None; a
# nullable("value") argument's NULL is no value at all, and a null value
# is given there as value(NULL).

said <- function(v) if (is_null(v)) "null" else sprintf("number %s", value_data(v))

case("an R keeper served and called", with_library({
  Keeper <- kind("keeper", floor_hash = 2387063185,
    keep = method(value = "value", returns = "string", required = TRUE, fallible = TRUE),
    keep_if = method(value = nullable("value"), returns = "string", required = TRUE, fallible = TRUE),
    class = "GtKeeperKind", where = globalenv())
  methods::setClass("GtSays", contains = "GtKeeperKind", where = globalenv())
  methods::setMethod("keep", "GtSays", function(self, value) said(value), where = globalenv())
  methods::setMethod("keep_if", "GtSays", function(self, value) if (is.null(value)) "nothing" else said(value),
    where = globalenv())
  reg <- registry("r-keeper", "0.1")
  reg$register_library(guatiao_library("r_keeper_says", "0.1.0", providers = list("GtSays")))
  k <- reg$bind("r_keeper_says_gt_says", Keeper)
  expect_equal(keep(k, NULL), "null")
  expect_equal(keep(k, 7L), "number 7")
  expect_equal(keep_if(k, NULL), "nothing")
  expect_equal(keep_if(k, value(NULL)), "null")
  expect_equal(keep_if(k, 7L), "number 7")
  # The same table taken for one whose keep is nullable sends it a null
  # pointer, which a slot that is not nullable refuses.
  loose <- new.env(parent = globalenv())
  Loose <- kind("keeper", floor_hash = 2387063185,
    keep = method(value = nullable("value"), returns = "string", required = TRUE, fallible = TRUE),
    keep_if = method(value = nullable("value"), returns = "string", required = TRUE, fallible = TRUE),
    class = "GtLooseKeeper", where = loose)
  e <- expect_error(get("keep", loose)(reg$bind("r_keeper_says_gt_says", Loose), NULL), "guatiao_error")
  expect_equal(e$status, "NullArgument")
  reg$close()
}))

case("a kind read from its description is nullable where it says", with_repo({
  text <- paste(readLines(repo_file("examples", "keeper_library", "keeper.kinds.json"), warn = FALSE), collapse = "\n")
  K <- kinds_of(text, class = function(n) "GtDescribedKeeper")$keeper
  expect_equal(K$codes$keep$args[[1L]]$code, 20L)
  expect_equal(K$codes$keep_if$args[[1L]]$code, 23L)
}))

case("a Rust keeper's Option<i64> reads NULL as None", with_library({
  reg <- registry("r-keeper-rust", "0.1")
  reg$scan_dir(LIBRARY_DIR, rules = "kind=keeper")
  into <- new.env(parent = globalenv())
  K <- kinds_of(reg$kind_descriptions("keeper_library_keeps"), class = function(n) "GtRustKeeper", where = into)$keeper
  k <- reg$bind("keeper_library_keeps", K)
  expect_equal(get("keep", into)(k, NULL), "none")
  expect_equal(get("keep", into)(k, 7L), "number 7")
  expect_equal(get("keep_if", into)(k, NULL), "nothing")
  expect_equal(get("keep_if", into)(k, value(NULL)), "null")
  reg$close()
}))
