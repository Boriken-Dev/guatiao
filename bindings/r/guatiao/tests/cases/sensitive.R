# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Secrets in the wiping allocator: wiping_alloc(), is_sensitive(),
# print/format/str hiding, reveal(ref, f), wipe(), and sensitive kind slots.

SECRET <- "hunter2"

case("wiping_alloc builds sensitive values and print hides them", with_library({
  w <- wiping_alloc()
  secret <- value(list(password = SECRET, token = as.raw(c(1, 2, 3))), alloc = w)
  expect_true(is_sensitive(secret))
  expect_true(is_sensitive(secret$password))
  expect_true(is_sensitive(secret$token))
  expect_true(grepl("[sensitive]", paste(capture.output(print(secret)), collapse = "\n"), fixed = TRUE))
  expect_true(!grepl(SECRET, paste(capture.output(print(secret)), collapse = "\n"), fixed = TRUE))
  expect_true(grepl("[sensitive]", format(secret), fixed = TRUE))
  expect_true(grepl("[sensitive]", paste(capture.output(str(secret)), collapse = "\n"), fixed = TRUE))
  expect_true(grepl("[sensitive]", paste(capture.output(print(secret$password)), collapse = "\n"), fixed = TRUE))
  expect_true(!grepl(SECRET, paste(capture.output(print(secret$password)), collapse = "\n"), fixed = TRUE))

  copy <- value(secret)
  expect_true(is_sensitive(copy))
  close(copy)
  close(secret)

  plain <- value(list(user = "alice"))
  expect_true(!is_sensitive(plain))
  expect_true(!is_sensitive(plain$user))
  expect_true(!is_sensitive("alice"))
  expect_true(grepl("alice", paste(capture.output(print(plain)), collapse = "\n"), fixed = TRUE))
  close(plain)

  if (!is.null(fixture())) {
    expect_true(fx("fx_alloc_is_wiping", core_library(), w))
    expect_true(!fx("fx_alloc_is_wiping", core_library(), .Call(gt$C_alloc_binding)))
  }
}))

case("reveal reads bytes where they live, refuses writes, and expires with the call", with_library({
  secret <- value(list(text = SECRET, num = number("12345"), raw = as.raw(c(0, 1, 2, 255)), empty = ""),
    alloc = wiping_alloc())
  saved <- NULL
  got <- reveal(secret$text, function(view) {
    saved <<- view
    expect_true(inherits(view, "guatiao_revealed"))
    expect_equal(length(view), nchar(SECRET))
    expect_equal(as.raw(view), charToRaw(SECRET))
    expect_equal(view[], charToRaw(SECRET))
    expect_equal(view[1:3], charToRaw("hun"))
    expect_equal(view[[7]], charToRaw("2"))
    expect_equal(view[-1], charToRaw("unter2"))
    expect_equal(view[c(TRUE, FALSE)], charToRaw("hne2"))
    expect_true(grepl("7 bytes", format(view), fixed = TRUE))
    expect_error(view[1] <- as.raw(0))
    expect_error(view[[1]] <- as.raw(0))
    length(view)
  })
  expect_equal(got, nchar(SECRET))
  expect_true(grepl("expired", format(saved), fixed = TRUE))
  expect_error(length(saved), "guatiao_error")
  expect_error(as.raw(saved), "guatiao_error")
  expect_error(saved[1], "guatiao_error")
  expect_error(saved[[1]], "guatiao_error")

  expect_equal(reveal(secret$num, function(v) rawToChar(as.raw(v))), "12345")
  expect_equal(reveal(secret$raw, as.raw), as.raw(c(0, 1, 2, 255)))
  expect_equal(reveal(secret$empty, function(v) list(len = length(v), raw = as.raw(v))), list(len = 0L, raw = raw(0)))

  # An error inside the callback still expires the view and releases the claim.
  e <- expect_error(reveal(secret$text, function(v) {
    saved <<- v
    stop("boom")
  }), "error")
  expect_equal(conditionMessage(e), "boom")
  expect_error(length(saved), "guatiao_error")
  # A view may still close afterwards.
  expect_error(reveal(secret, function(v) NULL), "guatiao_error")
  close(secret)
}))

case("reveal and lent mutually block close, wipe, mutations, and handing over", with_examples({
  secret <- value(list(name = SECRET, n = 1L), alloc = wiping_alloc())
  ve <- new.env(parent = globalenv())
  pair <- kind("reveal_pair", floor_hash = 99,
    probe_cfg = method(cfg = lent("map"), returns = "bool", required = TRUE),
    take_cfg = method(cfg = taken("map"), returns = "bool", required = TRUE),
    where = ve)
  methods::setClass("GtRevealPair", contains = "RevealPair", where = ve)
  lent_checks <- list()
  methods::setMethod("probe_cfg", "GtRevealPair", function(self, cfg) {
    # Reading the borrowed parameter succeeds; touching the lent owner fails.
    lent_checks$borrowed <<- reveal(cfg$name, as.raw)
    lent_checks$reveal_owner <<- tryCatch(reveal(secret$name, as.raw), error = function(e) e)
    lent_checks$close_owner <<- tryCatch(close(secret), error = function(e) e)
    lent_checks$wipe_owner <<- tryCatch(wipe(secret), error = function(e) e)
    lent_checks$write_owner <<- tryCatch({ secret$n <- 2L; NULL }, error = function(e) e)
    TRUE
  }, where = ve)
  methods::setMethod("take_cfg", "GtRevealPair", function(self, cfg) {
    close(cfg)
    TRUE
  }, where = ve)
  reg <- registry("r-reveal-claims", "0.1")
  reg$register_library(guatiao_library("r_reveal_claims", "0.1.0", providers = list(provider("GtRevealPair", where = NULL))))
  remote <- reg$bind("r_reveal_claims_gt_reveal_pair", pair)

  reveal(secret$name, function(v) {
    expect_error(close(secret), "guatiao_error")
    expect_error(wipe(secret), "guatiao_error")
    expect_error(secret$n <- 2L, "guatiao_error")
    expect_error(delete(secret, "n"), "guatiao_error")
    expect_error(clear(secret), "guatiao_error")
    expect_error(merge_from(secret, list(a = 1L)), "guatiao_error")
    expect_error(ve$probe_cfg(remote, secret), "guatiao_error")
    expect_error(ve$take_cfg(remote, secret), "guatiao_error")
    # Nested read-only reveal on the same value succeeds.
    expect_equal(reveal(secret$name, length), nchar(SECRET))
  })
  expect_true(isTRUE(ve$probe_cfg(remote, secret)))
  expect_equal(lent_checks$borrowed, charToRaw(SECRET))
  expect_true(inherits(lent_checks$reveal_owner, "guatiao_error"))
  expect_true(inherits(lent_checks$close_owner, "guatiao_error"))
  expect_true(inherits(lent_checks$wipe_owner, "guatiao_error"))
  expect_true(inherits(lent_checks$write_owner, "guatiao_error"))
  # After the lent call returns, reveal and wipe work again.
  expect_equal(reveal(secret$name, as.raw), charToRaw(SECRET))
  close(secret)
  reg$close()
}))

case("an allocator the caller wrote is wiping when it claims the bit", with_library({
  if (is.null(fixture())) {
    skip_case("no C compiler: the fixture is not built")
  } else {
    lib <- core_library()
    mine <- fx("fx_watching_new", lib, SECRET)
    expect_true(!fx("fx_alloc_is_wiping", lib, mine))
    plain <- value(list(password = SECRET), alloc = mine)
    expect_true(!is_sensitive(plain))
    close(plain)
    fx("fx_watching_flags", mine, 1L)
    expect_true(fx("fx_alloc_is_wiping", lib, mine))
    claimed <- value(list(password = SECRET), alloc = mine)
    expect_true(is_sensitive(claimed))
    close(claimed)
    fx("fx_watching_flags", mine, 2L)
    expect_true(!fx("fx_alloc_is_wiping", lib, mine))
  }
}))

case("wipe overwrites a tree in an allocator that does not", with_library({
  if (is.null(fixture())) {
    skip_case("no C compiler: the fixture is not built")
  } else {
    lib <- core_library()
    control <- fx("fx_watching_new", lib, SECRET)
    close(value(list(password = SECRET, key = as.raw(charToRaw(SECRET))), alloc = control))
    expect_true(fx("fx_watching_hits", control) >= 2L)

    watching <- fx("fx_watching_new", lib, SECRET)
    secret <- value(list(password = SECRET, key = as.raw(charToRaw(SECRET))), alloc = watching)
    wipe(secret)
    expect_equal(fx("fx_watching_hits", watching), 0L)
    expect_true(is_open(secret))
    expect_true(is_null(secret))
    close(secret)
  }
}))

case("a sensitive slot answers a value in the wiping allocator, text included, with no hash change", with_examples({
  ve <- new.env(parent = globalenv())
  Vault <- kind("r_vault", floor_hash = 4242,
    read_secret = method(key = "string", returns = "map", required = TRUE, fallible = TRUE, sensitive = TRUE),
    pin_secret = method(returns = "string", required = TRUE, sensitive = TRUE),
    label_text = method(returns = "string", required = TRUE),
    where = ve)
  PlainVault <- kind("r_plain_vault", floor_hash = 4242,
    read_secret = method(key = "string", returns = "map", required = TRUE, fallible = TRUE),
    pin_secret = method(returns = "string", required = TRUE),
    label_text = method(returns = "string", required = TRUE),
    where = ve)
  expect_equal(Vault$floor_hash, PlainVault$floor_hash)

  methods::setClass("GtKeeper", contains = c("RVault", "RPlainVault"), where = ve)
  methods::setMethod("read_secret", "GtKeeper", function(self, key) list(key = key, secret = SECRET), where = ve)
  methods::setMethod("pin_secret", "GtKeeper", function(self) SECRET, where = ve)
  methods::setMethod("label_text", "GtKeeper", function(self) "keeper", where = ve)

  reg <- registry("r-vault", "0.1")
  reg$register_library(guatiao_library("r_vault_lib", "0.1.0",
    providers = list(provider("GtKeeper", serves = list(Vault, PlainVault), where = NULL))))

  vault <- reg$bind("r_vault_lib_gt_keeper", Vault)
  answer <- ve$read_secret(vault, "k")
  expect_true(inherits(answer, "guatiao_value"))
  expect_true(is_sensitive(answer))
  expect_true(!grepl(SECRET, paste(capture.output(print(answer)), collapse = "\n"), fixed = TRUE))
  expect_equal(reveal(answer$secret, as.raw), charToRaw(SECRET))
  if (!is.null(fixture())) {
    expect_true(fx("fx_node_alloc_is_wiping", core_library(), .Call(gt$C_node_pointer, answer)))
  }
  close(answer)

  pin_val <- ve$pin_secret(vault)
  expect_true(inherits(pin_val, "guatiao_value"))
  expect_equal(tag(pin_val), "string")
  expect_true(is_sensitive(pin_val))
  expect_equal(reveal(pin_val, as.raw), charToRaw(SECRET))
  if (!is.null(fixture())) {
    expect_true(fx("fx_node_alloc_is_wiping", core_library(), .Call(gt$C_node_pointer, pin_val)))
    t <- reg$provider_table("r_vault_lib_gt_keeper", "r_vault")
    expect_true(fx("fx_vault_pin_is_wiping", core_library(), t$table, t$ctx))
  }
  close(pin_val)
  expect_equal(ve$label_text(vault), "keeper")

  plain <- reg$bind("r_vault_lib_gt_keeper", PlainVault)
  expect_equal(ve$pin_secret(plain), SECRET)
  plain_read <- ve$read_secret(plain, "k")
  expect_true(!is_sensitive(plain_read))
  close(plain_read)
  reg$close()
}))

case("kinds_of carries the sensitive mark from a description document", with_library({
  doc <- '{
    "kinds": [{
      "name": "desc_vault",
      "floor_hash": 4242,
      "object": false,
      "slots": [
        {"name": "fetch_secret", "args": [{"name": "key", "type": "str"}], "answer": {"type": "map"}, "required": true, "fallible": true, "sensitive": true},
        {"name": "take_pin", "args": [], "answer": {"type": "text"}, "required": true, "fallible": false, "sensitive": true},
        {"name": "show_label", "args": [], "answer": {"type": "text"}, "required": true, "fallible": false}
      ]
    }]
  }'
  ks <- new.env(parent = globalenv())
  loaded <- kinds_of(doc, where = ks)
  dv <- loaded$desc_vault
  expect_equal(unname(vapply(dv$slots, function(s) s$sensitive, logical(1))), c(TRUE, TRUE, FALSE))
  methods::setClass("GtDescKeeper", contains = "DescVault", where = ks)
  methods::setMethod("fetch_secret", "GtDescKeeper", function(self, key) list(key = key, secret = SECRET), where = ks)
  methods::setMethod("take_pin", "GtDescKeeper", function(self) value(SECRET, alloc = wiping_alloc()), where = ks)
  methods::setMethod("show_label", "GtDescKeeper", function(self) "desc", where = ks)
  reg <- registry("r-desc-vault", "0.1")
  reg$register_library(guatiao_library("r_desc_vault", "0.1.0",
    providers = list(provider("GtDescKeeper", serves = list(dv), where = NULL))))
  v <- reg$bind("r_desc_vault_gt_desc_keeper", dv)
  p <- ks$take_pin(v)
  expect_true(inherits(p, "guatiao_value") && is_sensitive(p))
  expect_equal(reveal(p, as.raw), charToRaw(SECRET))
  close(p)
  r <- ks$fetch_secret(v, "a")
  expect_true(inherits(r, "guatiao_value") && is_sensitive(r))
  close(r)
  expect_equal(ks$show_label(v), "desc")
  reg$close()
}))

case("a borrowed argument holds the caller's value for the call, and reveal reads what stays", with_examples({
  watching <- if (!is.null(fixture())) fx("fx_watching_new", core_library(), SECRET) else wiping_alloc()
  secret <- value(list(t = SECRET, n = 1L), alloc = watching)
  ve <- new.env(parent = globalenv())
  look <- kind("borrow_look", floor_hash = 77,
    see = method(cfg = "map", returns = "bool", required = TRUE),
    lend = method(cfg = lent("map"), returns = "bool", required = TRUE),
    both = method(a = "map", b = lent("map"), returns = "bool", required = TRUE),
    both_rev = method(a = lent("map"), b = "map", returns = "bool", required = TRUE),
    two = method(a = "map", b = "map", returns = "bool", required = TRUE),
    where = ve)
  methods::setClass("GtBorrowLook", contains = "BorrowLook", where = ve)
  seen <- list()
  remote <- NULL
  methods::setMethod("see", "GtBorrowLook", function(self, cfg) {
    seen$read <<- reveal(cfg$t, function(b) {
      seen$close <<- tryCatch(close(secret), error = function(e) e)
      seen$wipe <<- tryCatch(wipe(secret), error = function(e) e)
      seen$write <<- tryCatch({ secret$n <- 2L; NULL }, error = function(e) e)
      seen$delete <<- tryCatch(delete(secret, "n"), error = function(e) e)
      seen$lend <<- tryCatch(ve$lend(remote, secret), error = function(e) e)
      seen$still <<- as.raw(b)
      b[1]
    })
    seen$after_reveal <<- tryCatch(close(secret), error = function(e) e)
    TRUE
  }, where = ve)
  methods::setMethod("lend", "GtBorrowLook", function(self, cfg) TRUE, where = ve)
  methods::setMethod("both", "GtBorrowLook", function(self, a, b) TRUE, where = ve)
  methods::setMethod("both_rev", "GtBorrowLook", function(self, a, b) TRUE, where = ve)
  methods::setMethod("two", "GtBorrowLook", function(self, a, b) TRUE, where = ve)
  reg <- registry("r-borrow-look", "0.1")
  reg$register_library(guatiao_library("r_borrow_look", "0.1.0", providers = list(provider("GtBorrowLook", where = NULL))))
  remote <- reg$bind("r_borrow_look_gt_borrow_look", look)

  expect_true(isTRUE(ve$see(remote, secret)))
  expect_true(inherits(seen$close, "guatiao_error"))
  expect_true(inherits(seen$wipe, "guatiao_error"))
  expect_true(inherits(seen$write, "guatiao_error"))
  expect_true(inherits(seen$delete, "guatiao_error"))
  expect_true(inherits(seen$lend, "guatiao_error"))
  expect_true(inherits(seen$after_reveal, "guatiao_error"))
  expect_equal(seen$still, charToRaw(SECRET))
  expect_equal(seen$read, charToRaw(SECRET)[1])

  # The same value both borrowed and lent in one call is refused, in either order.
  expect_error(ve$both(remote, secret, secret), "guatiao_error")
  expect_error(ve$both_rev(remote, secret, secret), "guatiao_error")
  # Two borrows of one value are fine, and every hold is released after.
  expect_true(isTRUE(ve$two(remote, secret, secret)))
  secret$n <- 3L
  expect_equal(value_data(secret$n), 3L)
  wipe(secret)
  if (!is.null(fixture())) expect_equal(fx("fx_watching_hits", watching), 0L)
  close(secret)
  reg$close()
}))

case("a sensitive tree answer whose carrier names no allocator is built in the wiping allocator", with_examples({
  if (is.null(fixture())) {
    skip_case("no C compiler: the fixture is not built")
  } else {
    ve <- new.env(parent = globalenv())
    Vault <- kind("r_bare_vault", floor_hash = 4243,
      read_secret = method(key = "string", returns = "map", required = TRUE, fallible = TRUE, sensitive = TRUE),
      where = ve)
    methods::setClass("GtBareKeeper", contains = "RBareVault", where = ve)
    methods::setMethod("read_secret", "GtBareKeeper", function(self, key) list(key = key, secret = SECRET), where = ve)
    reg <- registry("r-bare-vault", "0.1")
    reg$register_library(guatiao_library("r_bare_vault_lib", "0.1.0",
      providers = list(provider("GtBareKeeper", serves = list(Vault), where = NULL))))
    t <- reg$provider_table("r_bare_vault_lib_gt_bare_keeper", "r_bare_vault")
    expect_true(fx("fx_vault_read_bare_carrier", core_library(), t$table, t$ctx, "k"))
    reg$close()
  }
}))

# ---- a sensitive slot's refusal, arguments and refused answers ---------------------

case("a sensitive slot's refusal keeps its status and never its words; a plain slot's keeps them", with_examples({
  ve <- new.env(parent = globalenv())
  Vault <- kind("r_refusing_vault", floor_hash = 4244,
    read_secret = method(key = "string", returns = "map", required = TRUE, fallible = TRUE, sensitive = TRUE),
    pin_secret = method(returns = "string", required = TRUE, sensitive = TRUE),
    where = ve)
  Plain <- kind("r_refusing_plain", floor_hash = 4244,
    read_secret = method(key = "string", returns = "map", required = TRUE, fallible = TRUE),
    pin_secret = method(returns = "string", required = TRUE),
    where = ve)
  methods::setClass("GtRefuser", contains = c("RRefusingVault", "RRefusingPlain"), where = ve)
  methods::setMethod("read_secret", "GtRefuser", function(self, key) stop(guatiao_error("BadValue", SECRET)), where = ve)
  methods::setMethod("pin_secret", "GtRefuser", function(self) stop(guatiao_error("BadValue", SECRET)), where = ve)
  reg <- registry("r-refusing-vault", "0.1")
  reg$register_library(guatiao_library("r_refusing_lib", "0.1.0",
    providers = list(provider("GtRefuser", serves = list(Vault, Plain), where = NULL))))

  vault <- reg$bind("r_refusing_lib_gt_refuser", Vault)
  e <- expect_error(ve$read_secret(vault, "k"), "guatiao_error")
  expect_equal(e$status, "BadValue")
  expect_equal(e$message, "[sensitive]")
  expect_true(!grepl(SECRET, conditionMessage(e), fixed = TRUE))
  expect_true(!grepl(SECRET, paste(capture.output(print(e)), collapse = "\n"), fixed = TRUE))

  # A slot that cannot fail and fails anyway names no words either, in the error or the log.
  logged <- capture.output(e <- expect_error(ve$pin_secret(vault), "guatiao_error"), type = "message")
  expect_equal(e$message, "[sensitive]")
  expect_true(any(grepl("[sensitive]", logged, fixed = TRUE)))
  expect_true(!any(grepl(SECRET, logged, fixed = TRUE)))

  plain <- reg$bind("r_refusing_lib_gt_refuser", Plain)
  e <- expect_error(ve$read_secret(plain, "k"), "guatiao_error")
  expect_equal(e$status, "BadValue")
  expect_true(grepl(SECRET, e$message, fixed = TRUE))
  reg$close()
}))

case("a provider written in R builds a sensitive slot's refusal in the wiping allocator", with_examples({
  if (is.null(fixture())) {
    skip_case("no C compiler: the fixture is not built")
  } else {
    ve <- new.env(parent = globalenv())
    Vault <- kind("r_refusal_alloc", floor_hash = 4245,
      read_secret = method(key = "string", returns = "map", required = TRUE, fallible = TRUE, sensitive = TRUE),
      where = ve)
    Plain <- kind("r_refusal_plain", floor_hash = 4245,
      read_secret = method(key = "string", returns = "map", required = TRUE, fallible = TRUE),
      where = ve)
    methods::setClass("GtAllocRefuser", contains = c("RRefusalAlloc", "RRefusalPlain"), where = ve)
    methods::setMethod("read_secret", "GtAllocRefuser", function(self, key) stop(guatiao_error("BadValue", SECRET)), where = ve)
    reg <- registry("r-refusal-alloc", "0.1")
    reg$register_library(guatiao_library("r_refusal_alloc_lib", "0.1.0",
      providers = list(provider("GtAllocRefuser", serves = list(Vault, Plain), where = NULL))))
    t <- reg$provider_table("r_refusal_alloc_lib_gt_alloc_refuser", "r_refusal_alloc")
    expect_true(fx("fx_refusal_in_wiping", core_library(), t$table, t$ctx, "k"))
    p <- reg$provider_table("r_refusal_alloc_lib_gt_alloc_refuser", "r_refusal_plain")
    expect_true(!fx("fx_refusal_in_wiping", core_library(), p$table, p$ctx, "k"))
    reg$close()
  }
}))

case("a refusal wipes the provider's message and its map, list, text and value answers unread", with_examples({
  if (is.null(fixture())) {
    skip_case("no C compiler: the fixture is not built")
  } else {
    ve <- new.env(parent = globalenv())
    refusals <- function(sensitive, name) {
      kind(name, floor_hash = 4246,
        read_map = method(key = "string", returns = "map", required = TRUE, fallible = TRUE, sensitive = sensitive),
        read_list = method(key = "string", returns = "list", required = TRUE, fallible = TRUE, sensitive = sensitive),
        read_text = method(key = "string", returns = "string", required = TRUE, fallible = TRUE, sensitive = sensitive),
        read_value = method(key = "string", returns = "value", required = TRUE, fallible = TRUE, sensitive = sensitive),
        where = ve)
    }
    node_of <- function(v) .Call(gt$C_node_pointer, v)
    tm <- value(list(secret = SECRET))
    tl <- value(list(SECRET))
    tt <- value(SECRET)
    for (sensitive in c(TRUE, FALSE)) {
      K <- refusals(sensitive, if (sensitive) "r_refuser_wiped" else "r_refuser_plain")
      watching <- fx("fx_watching_new", core_library(), SECRET)
      t <- fx("fx_refuser_new", core_library(), watching, node_of(tm), node_of(tl), node_of(tt))
      remote <- bind_table(K, t[[1L]], t[[2L]], t[[3L]])
      for (slot in c("read_map", "read_list", "read_text", "read_value")) {
        e <- expect_error(get(slot, envir = ve)(remote, "k"), "guatiao_error")
        expect_equal(e$status, "BadValue")
        if (sensitive) {
          expect_equal(e$message, "[sensitive]")
        } else {
          expect_equal(e$message, SECRET)
        }
      }
      if (sensitive) {
        # Every answer and message was overwritten before it was freed.
        expect_equal(fx("fx_watching_hits", watching), 0L)
      } else {
        expect_true(fx("fx_watching_hits", watching) >= 4L)
      }
    }
    close(tm)
    close(tl)
    close(tt)
  }
}))

case("a sensitive slot's trees and values built from R data arrive in the wiping allocator", with_examples({
  ve <- new.env(parent = globalenv())
  Probe <- kind("r_arg_probe", floor_hash = 4247,
    probe = method(tree = "value", cfg = "map", items = "list", handed = taken("map"), moved = taken("list"),
      returns = "bool", required = TRUE, fallible = TRUE, sensitive = TRUE),
    where = ve)
  methods::setClass("GtArgProbe", contains = "RArgProbe", where = ve)
  seen <- list()
  methods::setMethod("probe", "GtArgProbe", function(self, tree, cfg, items, handed, moved) {
    seen <<- list(tree = is_sensitive(tree), cfg = is_sensitive(cfg), items = is_sensitive(items),
      handed = is_sensitive(handed), moved = is_sensitive(moved))
    TRUE
  }, where = ve)
  reg <- registry("r-arg-probe", "0.1")
  reg$register_library(guatiao_library("r_arg_probe_lib", "0.1.0", providers = list(provider("GtArgProbe", where = NULL))))
  remote <- reg$bind("r_arg_probe_lib_gt_arg_probe", Probe)

  expect_true(isTRUE(ve$probe(remote, list(a = SECRET), list(b = SECRET), list(SECRET), list(c = SECRET), list(SECRET))))
  expect_true(seen$tree && seen$cfg && seen$items && seen$handed && seen$moved)

  # A value the caller holds is passed as it is.
  mine <- value(list(a = "plain"))
  expect_true(isTRUE(ve$probe(remote, mine, mine, list("x"), value(list(c = 1L)), value(list(1L)))))
  expect_true(!seen$tree && !seen$cfg)
  close(mine)
  reg$close()
}))

case("a sensitive slot's text and bytes arguments arrive intact as copies apart from R's own", with_examples({
  if (is.null(fixture())) {
    skip_case("no C compiler: the fixture is not built")
  } else {
    ve <- new.env(parent = globalenv())
    Args <- kind("r_arg_buffers", floor_hash = 4248,
      probe = method(text = "string", blob = "bytes", required = TRUE, sensitive = TRUE),
      where = ve)
    t <- fx("fx_args_new", SECRET)
    remote <- bind_table(Args, t[[1L]], t[[2L]], t[[3L]])
    text <- SECRET
    blob <- charToRaw(SECRET)
    fx("fx_args_note", t[[3L]], text, blob)
    ve$probe(remote, text, blob)
    got <- fx("fx_args_seen", t[[3L]])
    expect_true(got[[1L]])
    expect_true(got[[2L]])
  }
}))
