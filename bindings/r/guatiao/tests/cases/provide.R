# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# A library written in R: its package is the library, its classes the
# providers. What a provider answers is built in the allocator its caller
# carried in, a lent tree grows in the allocator it records, and what it
# was handed is freed.

PREG <- NULL
KEPT <- new.env()

case("a package is its library", with_examples({
  lib <- library_of("rgreeter")
  expect_equal(lib$id, "rgreeter")
  expect_equal(lib$version, "1.0.0")
  expect_equal(vapply(lib$providers, function(p) p$name, ""), c("hello", "shouter"))
  expect_equal(lib$provider_ids, c("rgreeter_hello", "rgreeter_shouter"))
  expect_equal(lib$meta$authors, list("jose-pr <jose-pr@coqui.dev>"))
  expect_equal(lib$meta$license, "MPL-2.0")
  expect_equal(lib$meta$summary, "Greeters Written in R")
  expect_true(startsWith(lib$meta$description, "Greeters written in R"))
  expect_equal(lib$meta$urls$homepage, "https://github.com/Boriken-Dev/guatiao")
  expect_equal(lib$meta$notices[[1]]$component, "rgreeter")
  expect_true(grepl("Mozilla Public", lib$meta$notices[[1]]$text))
  expect_true(identical(library_of("rgreeter"), lib))
  expect_error(library_of(new.env()))
  PREG <- registry("r-provide", "0.1")
  PREG$register_library(lib)
  p <- PREG$provider("rgreeter_hello")
  expect_equal(p$display_name, "Hello, in R")
  expect_equal(sort(unlist(p$kinds)), c("counter", "greeter"))
  expect_true(isTRUE(PREG$provider("rgreeter_shouter")$has_config))
  schema <- PREG$provider_config("rgreeter_shouter")
  expect_equal(value_data(schema$required), list("prefix"))
  expect_equal(value_data(schema$properties$prefix$minLength), 1L)
  expect_equal(value_data(schema$properties$prefix$description), "What every greeting starts with.")
  close(schema)
  expect_true(is.null(PREG$provider_config("rgreeter_hello")))
}))

case("kinds and providers declared in a script", with_examples({
  Pair <- kind("pair", floor_hash = 7, both = method(a = taken("map"), b = taken("map"), returns = "int64", required = TRUE),
    where = globalenv())
  Mirror <- kind("mirror", floor_hash = 8, show_me = method(returns = "map", required = TRUE), where = globalenv())
  methods::setClass("GtSizes", contains = "Pair", where = globalenv())
  methods::setMethod("both", "GtSizes", function(self, a, b) {
    n <- length(a) + length(b)
    close(a)
    close(b)
    n
  }, where = globalenv())
  Summer <- kind("summer", floor_hash = 10, total = method(items = "list", returns = "int64", required = TRUE),
    where = globalenv())
  methods::setClass("GtAdds", contains = "Summer", where = globalenv())
  methods::setMethod("total", "GtAdds", function(self, items) {
    KEPT$refused <- c(KEPT$refused, tryCatch({
      push(items, 0L)
      "changed"
    }, error = function(e) conditionMessage(e)))
    sum(unlist(value_data(items)))
  }, where = globalenv())
  methods::setClass("GtBuilt", contains = "Mirror", where = globalenv())
  methods::setMethod("show_me", "GtBuilt", function(self) value(list(built = "here")), where = globalenv())
  methods::setClass("GtMissing", contains = "Pair", where = globalenv())
  methods::setClass("GtPicky", contains = "Greeter", where = globalenv())
  methods::setMethod("greet", "GtPicky", function(self, name) list(greeting = name), where = globalenv())
  expect_true(inherits(Pair, "guatiao_kind"))
  expect_error(kind("bad", floor_hash = 1, destroy = method(), object = TRUE, where = globalenv()))
  expect_error(kind("bad", floor_hash = 1, f = method(x = "nonesuch"), where = globalenv()))
  expect_error(kind("bad", floor_hash = 1, f = method(x = taken(Greeter)), where = globalenv()))
  # What no trait declares, refused with no description to check and no library.
  refused <- function(says, ..., object = FALSE) {
    e <- expect_error(kind("bad", floor_hash = 1, ..., object = object, where = globalenv()))
    expect_true(grepl(says, conditionMessage(e), fixed = TRUE))
  }
  refused("bad.header: the table's first field", header = method())
  refused("bad.fill(dst): bytes written in place cross on an object kind only", fill = method(dst = lent("bytes")))
  refused("bad.read(l): an object crosses on a fallible slot only", read = method(l = lent(Listener)))
  refused("bad.give(l): an object crosses on a fallible slot only", give = method(l = taken(Listener)))
  refused("bad.open answer: an object crosses on a fallible slot only", open = method(returns = Listener))
  refused("bad: a kind needs at least one slot; an empty table serves nothing")
  refused("an empty table serves nothing", object = TRUE)
  refused("bad.add: an argument names n a second time", add = method(n = "uint32", n = "uint32", returns = "uint32"))
  Fine <- kind("fine", floor_hash = 1, hand_back = method(l = lent(Listener), returns = Listener, fallible = TRUE),
    class = "GtFineKind", where = globalenv())
  expect_true(inherits(Fine, "guatiao_kind"))
  # An optional slot may come between required ones, as in a trait.
  Between <- kind("between", floor_hash = 9, f = method(required = TRUE), g = method(), h = method(required = TRUE),
    where = globalenv())
  expect_equal(unname(vapply(Between$slots, function(s) s$required, logical(1))), c(TRUE, FALSE, TRUE))
  # Slots whose names match kind()'s arguments, even by partial prefix, are
  # refused unless passed in slots = list(...), which joins after `...`.
  slot_ks <- new.env(parent = globalenv())
  Named <- kind("named", floor_hash = 10, first = method(returns = "int32"),
    slots = list(n = method(returns = "int32"), class = method(returns = "string"),
      where = method(returns = "string")),
    where = slot_ks)
  expect_equal(names(Named$slots), c("first", "n", "class", "where"))
  methods::setClass("GtNamed", contains = "Named", where = slot_ks)
  methods::setMethod("first", "GtNamed", function(self) 1L, where = slot_ks)
  methods::setMethod("n", "GtNamed", function(self) 2L, where = slot_ks)
  methods::setMethod("class", "GtNamed", function(self) "kind-class", where = slot_ks)
  methods::setMethod("where", "GtNamed", function(self) "kind-where", where = slot_ks)
  PREG$register_library(guatiao_library("r_named_slots", "0.1.0", providers = list(provider("GtNamed", where = slot_ks))))
  named_remote <- PREG$bind("r_named_slots_gt_named", Named)
  expect_equal(get("first", slot_ks)(named_remote), 1L)
  expect_equal(get("n", slot_ks)(named_remote), 2L)
  expect_equal(get("class", slot_ks)(named_remote), "kind-class")
  expect_equal(get("where", slot_ks)(named_remote), "kind-where")
  refused_arg <- function(arg, expr) {
    e <- expect_error(eval(substitute(expr)), "error")
    msg <- conditionMessage(e)
    expect_true(grepl(arg, msg, fixed = TRUE) && grepl("slots = list(", msg, fixed = TRUE), msg)
  }
  refused_arg("name", kind("bad", floor_hash = 1, n = method(), where = slot_ks))
  refused_arg("name", kind("bad", floor_hash = 1, na = method(), where = slot_ks))
  refused_arg("name", kind(name = method(), floor_hash = 1, where = slot_ks))
  refused_arg("floor_hash", kind("bad", 1, f = method(), where = slot_ks))
  refused_arg("floor_hash", kind("bad", floor_hash = method(), where = slot_ks))
  refused_arg("object", kind("bad", floor_hash = 1, object = method(), where = slot_ks))
  refused_arg("class", kind("bad", floor_hash = 1, class = method(), where = slot_ks))
  refused_arg("int64", kind("bad", floor_hash = 1, int64 = method(), where = slot_ks))
  refused_arg("where", kind("bad", floor_hash = 1, where = method()))
  refused("bad: slot a is declared twice", a = method(), slots = list(a = method()))
}))

case("a provider is checked when its library is made", with_examples({
  expect_error(guatiao_library("lib", "1", providers = list("GtMissing")))
  expect_error(provider("GtListener", where = NULL)) # serves no kind
  expect_error(provider("GtPicky", serves = list(Listener), where = NULL)) # an object kind
  expect_error(guatiao_library("lib", "1", providers = list("GtPicky", provider("GtPicky", where = NULL))))
}))

case("what a provider answers lands in the caller's allocator", with_examples({
  if (is.null(fixture())) {
    skip_case("no C compiler: the fixture is not built")
  } else {
    c <- counting()
    t <- PREG$provider_table("rgreeter_hello", "greeter")
    lib <- core_library()
    got <- fx("fx_greet_into_alloc", lib, t$table, t$ctx, "ana", c)
    expect_equal(got, c(0L, 1L))
    expect_equal(live(c), 0)
    got <- fx("fx_greet_into_alloc", lib, t$table, t$ctx, "", c)
    expect_equal(got, c(7L, 0L))
    # A value the method built elsewhere is copied into the carrier's allocator.
    PREG$register_library(guatiao_library("r_mirror", "0.1.0", providers = list("GtBuilt")))
    m <- PREG$bind("r_mirror_gt_built", Mirror)
    answer <- show_me(m)
    expect_equal(value_data(answer), list(built = "here"))
    close(answer)
  }
}))

case("a lent map grows in the allocator it records", with_examples({
  c <- counting()
  config <- value(list(name = "bo"), alloc = c)
  before <- live(c)
  expect_true(isTRUE(check(PREG$bind("rgreeter_hello", Greeter), config)))
  expect_true(live(c) > before)
  expect_equal(value_data(config), list(name = "bo", greeting = "hello, bo"))
  close(config)
  expect_equal(live(c), 0)
}))

case("a map handed over is freed, whatever the provider answers", with_examples({
  c <- counting()
  g <- PREG$bind("rgreeter_hello", Greeter)
  config <- value(list(name = "ana"), alloc = c)
  close(greet_from(g, config))
  expect_equal(live(c), 0)
  refused <- value(list(name = ""), alloc = c)
  expect_error(greet_from(g, refused), "guatiao_error")
  invisible(gc())
  expect_equal(live(c), 0)
}))

case("a map handed over and kept is all the provider's own", with_examples({
  # Handed over in the caller's allocator, it is moved into this binding's
  # before the method keeps it.
  methods::setClass("GtKeeper", contains = "Greeter", where = globalenv())
  methods::setMethod("greet", "GtKeeper", function(self, name) list(greeting = name), where = globalenv())
  methods::setMethod("greet_from", "GtKeeper", function(self, config) {
    KEPT$maps <- c(KEPT$maps, list(config))
    list(greeting = "kept")
  }, where = globalenv())
  KEPT$maps <- list()
  reg <- registry("r-keeper", "0.1")
  reg$register_library(guatiao_library("r_keeper", "0.1.0", providers = list("GtKeeper")))
  c <- counting()
  answer <- greet_from(reg$bind("r_keeper_gt_keeper", Greeter), value(list(name = "ivy"), alloc = c))
  expect_equal(value_data(answer), list(greeting = "kept"))
  close(answer)
  expect_equal(live(c), 0)
  expect_equal(length(KEPT$maps), 1L)
  expect_equal(value_data(KEPT$maps[[1]]), list(name = "ivy"))
  close(KEPT$maps[[1]])
  KEPT$maps <- list()
  reg$close()
}))

case("a call refused at one handed-over argument still takes the others", with_examples({
  if (is.null(fixture())) {
    skip_case("no C compiler: the fixture is not built")
  } else {
    PREG$register_library(guatiao_library("r_pair_refused", "0.1.0", providers = list("GtSizes")))
    t <- PREG$provider_table("r_pair_refused_gt_sizes", "pair")
    c <- counting()
    handed <- value(list(b = 2L), alloc = c)
    # Refused as itself, not as an R error ending the call.
    st <- suppressWarnings(fx("fx_both_after_null", t$table, t$ctx, .Call(gt$C_node_pointer, handed)))
    expect_equal(st, 11L)
    expect_equal(live(c), 0)
    close(handed)
    # An object handed over after an argument R refuses is the callee's too.
    Pocket <- kind("pocket", floor_hash = 9, put = method(label = "string", item = taken(Listener), required = TRUE,
      fallible = TRUE), where = globalenv())
    methods::setClass("GtPocket", contains = "Pocket", where = globalenv())
    methods::setMethod("put", "GtPocket", function(self, label, item) NULL, where = globalenv())
    PREG$register_library(guatiao_library("r_pocket", "0.1.0", providers = list("GtPocket")))
    t <- PREG$provider_table("r_pocket_gt_pocket", "pocket")
    before <- fx("fx_listeners_destroyed")
    expect_equal(fx("fx_put_refused", t$table, t$ctx), 7L)
    invisible(gc())
    expect_equal(fx("fx_listeners_destroyed"), before + 1L)
  }
}))

case("a list borrowed is read, and stays the caller's", with_examples({
  PREG$register_library(guatiao_library("r_adds", "0.1.0", providers = list("GtAdds")))
  s <- PREG$bind("r_adds_gt_adds", Summer)
  expect_equal(total(s, list(40L, 2L)), 42)
  held <- value(list(1L, 2L, 3L))
  expect_equal(total(s, held), 6)
  expect_equal(value_data(held), list(1L, 2L, 3L))
  close(held)
  expect_equal(length(KEPT$refused), 2L)
  expect_true(all(grepl("read-only", KEPT$refused, fixed = TRUE)))
}))

case("nothing crosses when an argument is refused before the call", with_examples({
  c <- counting()
  PREG$register_library(guatiao_library("r_pair", "0.1.0", providers = list("GtSizes")))
  p <- PREG$bind("r_pair_gt_sizes", Pair)
  first <- value(list(a = 1L), alloc = c)
  expect_error(both(p, first, list(1L)), "guatiao_error")
  expect_equal(value_data(first), list(a = 1L))
  expect_equal(both(p, first, list(b = 2L, c = 3L)), 3)
  expect_true(is_absent(first))
  expect_equal(live(c), 0)
}))

case("an instance per configuration, closed when its host destroys it", with_examples({
  CLOSED <- 0
  config_class("GtClosingConfig", label = field("character", default = "x"), where = globalenv())
  methods::setClass("GtClosing", contains = "Greeter", slots = c(config = "GtClosingConfig"), where = globalenv())
  methods::setMethod("greet", "GtClosing", function(self, name) list(greeting = name), where = globalenv())
  registerS3method("destroy", "GtClosing", function(x, ...) CLOSED <<- CLOSED + 1)
  lib <- guatiao_library("r_closing", "0.1.0", providers = list(provider("GtClosing", config = "GtClosingConfig", where = NULL)))
  PREG$register_library(lib)
  e <- expect_error(PREG$create("r_closing_gt_closing", list(label = 1L)), "guatiao_error")
  expect_equal(e$status, "BadValue")
  inst <- PREG$create("r_closing_gt_closing", list())
  expect_equal(live_instances(lib), 1)
  e <- expect_error(PREG$unload("r_closing"), "guatiao_error")
  expect_equal(e$status, "WrongKind") # linked, not mapped
  if (!is.null(fixture())) {
    info <- .Call(gt$C_library_info, lib$ptr)
    expect_equal(fx("fx_library_unload", info), 14L)
  }
  inst$close()
  inst$close()
  expect_equal(CLOSED, 1)
  expect_equal(live_instances(lib), 0)
  if (!is.null(fixture())) expect_equal(fx("fx_library_unload", .Call(gt$C_library_info, lib$ptr)), 0L)
  PREG$retire("r_closing")
  expect_true(!any(vapply(PREG$providers(), function(p) p$id == "r_closing_gt_closing", logical(1))))
}))

case("create builds nothing when it has nowhere to put the instance", with_examples({
  if (is.null(fixture())) {
    skip_case("no C compiler: the fixture is not built")
  } else {
    lib <- library_of("rgreeter")
    before <- live_objects()
    config <- value(list(prefix = "hey"))
    st <- fx("fx_create_null_out", core_library(), .Call(gt$C_library_info, lib$ptr), 1L,
      .Call(gt$C_node_pointer, config))
    expect_equal(st, 11L)
    expect_equal(live_objects(), before)
    close(config)
  }
}))

case("a provider says why it cannot run here", with_examples({
  WHY <- "not on this machine"
  PREG$register_library(guatiao_library("r_picky", "0.1.0",
    providers = list(provider("GtPicky", available = function() WHY, where = NULL))))
  expect_equal(PREG$provider_available("r_picky_gt_picky"), list(available = FALSE, reason = "not on this machine"))
  expect_true(!any(vapply(PREG$available("greeter"), function(p) p$id == "r_picky_gt_picky", logical(1))))
  WHY <- NULL
  expect_equal(PREG$provider_available("r_picky_gt_picky"), list(available = TRUE, reason = NULL))
}))

case("a closed library declines a host", with_examples({
  lib <- guatiao_library("r_declines", "0.1.0", providers = list("GtPicky"))
  e <- gt$.gt_entry(lib)
  close(lib)
  if (!is.null(fixture())) expect_true(!fx("fx_entry_answers", e))
  PREG$register_entry("r_declines", e)
  expect_true(!any(vapply(PREG$providers(), function(p) identical(p$library, "r_declines"), logical(1))))
}))
