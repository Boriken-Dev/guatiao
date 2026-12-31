# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Secrets hidden by what a schema marks.

case("redaction", with_library({
  schema <- '{"type": "object", "properties": {"user": {"type": "string"},
    "password": {"type": "string", "writeOnly": true, "x-sensitive": true},
    "tls": {"type": "object", "properties": {"ca": {"type": "string"}, "key": {"$ref": "#/$defs/Key"}}},
    "recovery": {"type": "array", "items": {"type": "string", "x-sensitive": true}}},
    "$defs": {"Key": {"type": "string", "x-sensitive": true}}}'
  s <- value(read_json(schema))
  login <- list(user = "ana", password = "hunter2", tls = list(ca = "/ca", key = "k"),
    recovery = list("r1", "r2"), extra = "?")
  shown <- redact(s, login)
  expect_equal(value_data(shown), list(user = "ana", password = "[redacted]", tls = list(ca = "/ca", key = "[redacted]"),
    recovery = list("[redacted]", "[redacted]"), extra = "[redacted]"))
  close(shown)
  doc <- value(list(inner = login))
  expect_equal(value_data(redact(s, doc$inner, placeholder = "***")$password), "***")
  close(doc)
  expect_error(redact(list(1), login), "guatiao_error")
  shown <- redact(s, login)
  same <- unredact(s, shown, login)
  expect_equal(value_data(same), login)
  close(same)
  form <- value_data(shown)
  form$password <- "new password"
  form$recovery[[2]] <- "typed"
  back <- unredact(s, form, login)
  expect_equal(value_data(back)$password, "new password")
  expect_equal(value_data(back)$recovery, list("r1", "typed"))
  expect_equal(value_data(back)$tls$key, "k")
  close(back)
  close(shown)
  more <- list(recovery = list("[redacted]", "[redacted]", "[redacted]"))
  e <- expect_error(unredact(s, more, login), "guatiao_secrets_refused")
  expect_true(inherits(e, "guatiao_error"))
  expect_equal(e$refused$key, c("recovery[0]", "recovery[1]", "recovery[2]"))
  expect_true(all(is.na(e$refused$by)))
  expect_equal(conditionMessage(e),
    paste0("BadValue: these secrets have to be typed again: 'recovery[0]' (nothing is stored for it), ",
      "'recovery[1]' (nothing is stored for it), 'recovery[2]' (nothing is stored for it)"))
  expect_error(unredact(list(1), login, login), "guatiao_error")
  close(s)
}))

# A stored secret does not follow a changed destination: the shared vectors
# every language runs.

case("destinations: the shared vectors", with_library({
  file <- read_json(readLines(repo_file("crates", "guatiao", "tests", "vectors", "destinations.json"),
    encoding = "UTF-8"))
  expect_true(length(file$cases) > 0, "has cases")
  bounds_of <- function(list) data.frame(key = vapply(list, function(b) b$key, ""),
    by = vapply(list, function(b) if (is.null(b$by)) NA_character_ else b$by, ""), stringsAsFactors = FALSE)
  refusals <- 0L
  for (one in file$cases) {
    a <- counting()
    changed <- destinations_changed(one$schema, one$submitted, one$stored, one$placeholder, alloc = a)
    expect_equal(changed, bounds_of(one$changed), what = one$name)
    if (is.null(one[["refused"]])) {
      back <- unredact(one$schema, one$submitted, one$stored, one$placeholder, alloc = a)
      want <- value(one$value)
      expect_equal(value_data(back, numbers = "text"), value_data(want, numbers = "text"), what = one$name)
      close(want)
      close(back)
    } else {
      refusals <- refusals + 1L
      e <- expect_error(unredact(one$schema, one$submitted, one$stored, one$placeholder, alloc = a),
        "guatiao_secrets_refused", what = one$name)
      expect_equal(e$refused, bounds_of(one$refused), what = one$name)
      # Every secret of the file starts with s3cret.
      shown <- paste(c(conditionMessage(e), utils::capture.output(print(e), str(e), print(changed))), collapse = " ")
      expect_true(!grepl("s3cret", shown, fixed = TRUE), paste(one$name, "shows no secret"))
      expect_true(all(vapply(e$refused$key, grepl, NA, x = conditionMessage(e), fixed = TRUE)), one$name)
    }
    expect_equal(live(a), 0, what = paste(one$name, "frees"))
  }
  expect_true(refusals > 0L, "has refusals")
  expect_error(destinations_changed(list(1), list(), list()), "guatiao_error")
}))

# Where a value's secrets stand: the shared vectors every language runs.

case("secret places: the shared vectors", with_library({
  file <- read_json(readLines(repo_file("crates", "guatiao", "tests", "vectors", "secret_places.json"),
    encoding = "UTF-8"))
  expect_true(length(file$cases) > 0, "has cases")
  places_of <- function(list) data.frame(key = vapply(list, function(p) p$key, ""),
    declared = vapply(list, function(p) p$declared, NA), stringsAsFactors = FALSE)
  for (one in file$cases) {
    a <- counting()
    found <- secret_places(one$schema, one$value, alloc = a)
    expect_equal(found, places_of(one$places), what = one$name)
    expect_equal(live(a), 0, what = paste(one$name, "frees"))
    hidden <- redact(one$schema, one$value, one$placeholder)
    want <- value(one$redacted)
    expect_equal(value_data(hidden, numbers = "text"), value_data(want, numbers = "text"), what = one$name)
    close(want)
    close(hidden)
    # No value is in the answer; every secret of the file starts so.
    shown <- paste(utils::capture.output(print(found), str(found)), collapse = " ")
    expect_true(!grepl("s3cret", shown, fixed = TRUE), paste(one$name, "shows no secret"))
  }
  message(sprintf("%d secret_places cases ran", length(file$cases)))
  expect_error(secret_places(list(1), list()), "guatiao_error")
}))
