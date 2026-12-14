# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# An object kind whose slots are named as an agent session's are: a slot
# named close beside the remote's own destroy().

SESSION <- new.env()

case("a kind may have a slot named close, and destroy() ends the object", with_examples({
  # The kind's generic `close` is its own, so it lives in an environment of its own.
  ks <- new.env(parent = globalenv())
  Session <- kind("session", floor_hash = 11, session_id = method(returns = "string", required = TRUE),
    close = method(required = TRUE), object = TRUE, where = ks)
  Opener <- kind("opener", floor_hash = 12, open = method(returns = Session, required = TRUE, fallible = TRUE),
    where = ks)
  SESSION$closed <- 0
  SESSION$ended <- 0
  methods::setClass("GtSession", contains = "Session", where = ks)
  methods::setMethod("session_id", "GtSession", function(self) "abc-1", where = ks)
  methods::setMethod("close", "GtSession", function(self) SESSION$closed <- SESSION$closed + 1, where = ks)
  registerS3method("destroy", "GtSession", function(x, ...) SESSION$ended <- SESSION$ended + 1)
  methods::setClass("GtOpener", contains = "Opener", where = ks)
  methods::setMethod("open", "GtOpener", function(self) methods::new("GtSession"), where = ks)
  reg <- registry("r-sessions", "0.1")
  reg$register_library(guatiao_library("r_sessions", "0.1.0", providers = list(provider("GtOpener", where = ks))))
  talk <- get("open", ks)(reg$bind("r_sessions_gt_opener", Opener))
  expect_equal(get("session_id", ks)(talk), "abc-1")
  get("close", ks)(talk)
  expect_equal(SESSION$closed, 1)
  expect_equal(SESSION$ended, 0) # a slot named close ends nothing
  destroy(talk)
  expect_equal(SESSION$ended, 1)
  reg$close()
}))
