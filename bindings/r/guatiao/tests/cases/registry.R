# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# The registry against a real build: scanning, answers, instances, retire,
# collect and unload, and sources.

scanned <- function() {
  reg <- registry("r-tests", "0.1")
  reg$scan_dir(LIBRARY_DIR, rules = "kind=greeter")
  reg
}
ids <- function(list) vapply(list, function(p) p$id, "")

case("scans by rule and lists the providers", with_examples({
  reg <- registry("r-tests", "0.1")
  report <- reg$scan_dir(LIBRARY_DIR, rules = "kind=greeter")
  expect_true(any(grepl("derived_greeter", unlist(report$loaded))))
  expect_true(any(grepl("hello_library", unlist(report$loaded))))
  expect_true("derived_greeter_hello" %in% ids(reg$providers("greeter")))
  expect_true("hello_library_greeter" %in% ids(reg$providers("greeter")))
  reg$close()
}))

case("says a scan of a file names no directory, and a bad rule is the rule", with_examples({
  reg <- registry("r-tests", "0.1")
  file <- tempfile()
  writeLines("", file)
  e <- expect_error(reg$scan_dir(file, rules = "kind=greeter"), "guatiao_error")
  expect_equal(e$status, "NotFound")
  expect_true(grepl("no directory", conditionMessage(e)), conditionMessage(e))
  e <- expect_error(reg$scan_dir(LIBRARY_DIR, rules = "not a rule"), "guatiao_error")
  expect_equal(e$status, "BadValue")
  expect_true(grepl("a rule that is not one", conditionMessage(e)), conditionMessage(e))
  unlink(file)
  reg$close()
}))

case("answers the documented fields for the best provider", with_examples({
  reg <- scanned()
  best <- reg$best("greeter")
  for (f in c("key", "id", "version", "library", "display_name", "from", "kinds", "has_config", "vtable_size")) {
    expect_true(f %in% names(best), f)
  }
  expect_true("greeter" %in% unlist(best$kinds))
  why <- reg$why_not("nothing-claims-this-kind")
  expect_true(identical(why$available, FALSE) && identical(why$why, "nothing-claims-it"))
  e <- expect_error(reg$provider("nonesuch"), "guatiao_error")
  expect_equal(e$status, "NotFound")
  reg$close()
}))

case("answers a single table, and a table per kind", with_examples({
  reg <- scanned()
  t <- reg$provider_table("hello_library_greeter")
  expect_true(!is.null(t$table) && t$size > 0)
  expect_true(is.null(reg$provider_table("derived_greeter_hello")$table))
  expect_true(!is.null(reg$provider_table("derived_greeter_hello", "greeter")$table))
  expect_true(is.null(reg$provider_table("derived_greeter_hello", "codec")$table))
  expect_true(is.numeric(count(reg$bind("derived_greeter_hello", Counter))))
  reg$close()
}))

case("a provider's meta is a copy carrying its form", with_examples({
  reg <- scanned()
  meta <- reg$provider_meta("derived_greeter_shouter")
  reg$close()
  sections <- vapply(value_data(meta$form$sections), function(s) s$id, "")
  expect_equal(sections, c("words", "volume"))
  close(meta)
  reg <- scanned()
  expect_true(is.null(reg$provider_meta("derived_greeter_hello")))
  e <- expect_error(reg$provider_meta("nobody"), "guatiao_error")
  expect_equal(e$status, "NotFound")
  reg$close()
}))

# Two kinds' C descriptions agree on everything a table is called by.
same_codes <- function(a, b) {
  identical(a$name, b$name) && isTRUE(all.equal(a$floor_hash, b$floor_hash)) && identical(a$object, b$object) &&
    identical(names(a$slots), names(b$slots)) &&
    identical(lapply(a$codes, function(c) list(vapply(c$args, function(x) x$code, 1L), c$ret$code)),
              lapply(b$codes, function(c) list(vapply(c$args, function(x) x$code, 1L), c$ret$code))) &&
    identical(lapply(a$slots, function(s) c(s$required, s$fallible)), lapply(b$slots, function(s) c(s$required, s$fallible)))
}

case("a kind loaded from its description is the kind kind() declares", with_examples({
  text <- paste(readLines(repo_file("examples", "greeter_kind", "include", "greeter_kind.kinds.json"), warn = FALSE),
    collapse = "\n")
  loaded <- kinds_of(text, class = function(n) paste0("Described", gt$.gt_camel(n)))
  expect_equal(names(loaded), c("greeter", "listener", "conversation", "counter", "wide"))
  expect_true(same_codes(loaded$greeter, Greeter))
  expect_true(same_codes(loaded$listener, Listener))
  expect_true(same_codes(loaded$conversation, Conversation))
  expect_true(same_codes(loaded$counter, Counter))
  expect_true(same_codes(loaded$wide, Wide))
  e <- expect_error(kinds_of('{"kinds": 3}'), "guatiao_error")
  expect_equal(e$status, "BadValue")
  borrowed_list <- list(kinds = list(list(name = "k", floor_hash = 1, object = FALSE,
    slots = list(list(name = "x", required = TRUE, fallible = FALSE,
      args = list(list(name = "a", type = "list", pass = "borrowed")))))))
  expect_true(inherits(kinds_of(borrowed_list, class = function(n) "GtBorrowedList")$k, "guatiao_kind"))
}))

case("a kind lending records, and one opening it, are refused by name and the rest made", {
  units <- list(name = "units", type = "records", record = "Unit", layout = 2401305515)
  run <- list(name = "run", floor_hash = 4180370995, object = TRUE,
    slots = list(list(name = "pull", required = TRUE, fallible = TRUE, args = list(units),
      answer = list(type = "u64"))))
  converter <- list(name = "converter", floor_hash = 2, object = FALSE,
    slots = list(list(name = "open", required = TRUE, fallible = TRUE, args = list(),
      answer = list(type = "object", kind = "run"))))
  plain <- list(name = "plain", floor_hash = 3, object = FALSE,
    slots = list(list(name = "count", required = TRUE, fallible = FALSE, args = list(), answer = list(type = "u32"))))
  why <- "slot `pull` takes records (`Unit`), which only Rust and C carry"
  expect_equal(gt$.gt_only_rust_and_c(list(converter, run, plain)),
    list(run = why, converter = sprintf("`converter` opens a `run`: %s", why)))
  said <- character()
  loaded <- withCallingHandlers(
    kinds_of(list(kinds = list(converter, run, plain)), class = function(n) paste0("GtRecords", gt$.gt_camel(n))),
    warning = function(w) {
      said <<- c(said, conditionMessage(w))
      invokeRestart("muffleWarning")
    })
  expect_equal(names(loaded), "plain")
  expect_equal(said, c(sprintf("the kind converter is not made in R: `converter` opens a `run`: %s", why),
    sprintf("the kind run is not made in R: %s", why)))
  run$object <- FALSE
  e <- expect_error(kinds_of(list(kinds = list(run))), "error")
  expect_true(grepl("records cross on an object kind only", conditionMessage(e), fixed = TRUE))
})

case("a kind that grew is refused by name", {
  shelf <- list(name = "shelf", floor_hash = 1144830774, object = FALSE, generations = list(2999282920),
    slots = list(list(name = "count", required = TRUE, fallible = FALSE, args = list(), answer = list(type = "u64")),
      list(name = "capacity", required = FALSE, fallible = FALSE, since = 1, args = list(), answer = list(type = "u64"))))
  plain <- list(name = "plain", floor_hash = 3, object = FALSE,
    slots = list(list(name = "count", required = TRUE, fallible = FALSE, args = list(), answer = list(type = "u32"))))
  said <- "the kind shelf grew: its description gives `since` or `generations`, which R does not read, so R declares no kind that grew"
  e <- expect_error(kinds_of(list(kinds = list(plain, shelf)), class = function(n) paste0("GtGrew", gt$.gt_camel(n))), "error")
  expect_equal(conditionMessage(e), said)
  expect_true(!methods::isClass("GtGrewPlain"), "nothing is made")
  slots_only <- shelf
  slots_only$generations <- NULL
  e <- expect_error(kinds_of(list(kinds = list(slots_only))), "error")
  expect_equal(conditionMessage(e), said)
})

case("the shelf kinds after they grew are refused as the library reads them", with_library(with_repo({
  path <- repo_file("examples", "shelf_kind", "include", "shelf_kind.kinds.json")
  e <- expect_error(kinds_of(readChar(path, file.size(path), useBytes = TRUE)), "error")
  expect_equal(conditionMessage(e),
    "the kind shelf grew: its description gives `since` or `generations`, which R does not read, so R declares no kind that grew")
})))

case("a host binds a kind from what the library carries", with_examples({
  reg <- scanned()
  document <- reg$kind_descriptions("derived_greeter_hello")
  expect_equal(vapply(document$kinds, function(k) k$name, ""), c("greeter", "listener", "conversation", "counter", "wide"))
  where <- new.env()
  carried <- kinds_of(document, class = function(n) paste0("Carried", gt$.gt_camel(n)), where = where)
  g <- reg$bind("derived_greeter_hello", carried$greeter)
  answer <- get("greet", envir = where)(g, "ana")
  expect_equal(value_data(answer), list(greeting = "hello, ana"))
  close(answer)
  expect_true(is.null(reg$kind_descriptions("hello_library_greeter")))
  e <- expect_error(reg$kind_descriptions("nobody"), "guatiao_error")
  expect_equal(e$status, "NotFound")
  reg$close()
}))

case("a kind described with slot names matching kind()'s arguments loads and runs", with_library({
  doc <- list(kinds = list(list(name = "named_doc", floor_hash = 17, object = FALSE,
    slots = list(
      list(name = "n", required = TRUE, fallible = FALSE, args = list(), answer = list(type = "i32")),
      list(name = "class", required = TRUE, fallible = FALSE, args = list(), answer = list(type = "text")),
      list(name = "where", required = TRUE, fallible = FALSE, args = list(), answer = list(type = "text"))))))
  slot_env <- new.env()
  ks <- kinds_of(doc, class = function(n) "GtNamedDoc", where = slot_env)
  expect_equal(names(ks$named_doc$slots), c("n", "class", "where"))
  methods::setClass("GtNamedDocImpl", contains = "GtNamedDoc", where = slot_env)
  methods::setMethod("n", "GtNamedDocImpl", function(self) 7L, where = slot_env)
  methods::setMethod("class", "GtNamedDocImpl", function(self) "cls-ok", where = slot_env)
  methods::setMethod("where", "GtNamedDocImpl", function(self) "where-ok", where = slot_env)
  reg <- registry("r-named-doc", "0.1")
  reg$register_library(guatiao_library("r_named_doc", "0.1.0",
    providers = list(provider("GtNamedDocImpl", where = slot_env))))
  remote <- reg$bind("r_named_doc_gt_named_doc_impl", ks$named_doc)
  expect_equal(get("n", envir = slot_env)(remote), 7L)
  expect_equal(get("class", envir = slot_env)(remote), "cls-ok")
  expect_equal(get("where", envir = slot_env)(remote), "where-ok")
  reg$close()
}))

case("builds an instance, and gives a copy of its configuration schema", with_examples({
  reg <- scanned()
  schema <- reg$provider_config("derived_greeter_shouter")
  expect_equal(tag(schema), "map")
  expect_true(is.null(reg$provider_config("derived_greeter_hello")))
  inst <- reg$create("derived_greeter_shouter", list(prefix = "hey"))
  g <- inst$bind(Greeter)
  expect_true(startsWith(value_data(greet(g, "ana")$greeting), "hey"))
  inst$close()
  inst$close()
  expect_error(greet(g, "ana"), "guatiao_closed")
  reg$close()
  expect_equal(tag(schema), "map") # a copy outlives the registry
  close(schema)
}))

case("the import search is the library's until the host names path", with_examples({
  reg <- registry("r-tests", "0.1")
  expect_equal(reg$import_search(), "library")
  reg$set_import_search("path")
  expect_equal(reg$import_search(), "path")
  e <- expect_error(reg$set_import_search("everywhere"), "guatiao_error")
  expect_equal(e$status, "BadValue")
  expect_equal(reg$import_search(), "path")
  reg$close()
}))

case("keys, ranks and re-keys", with_examples({
  reg <- scanned()
  reg$set_priority("derived_greeter_hello", 7)
  expect_equal(reg$priority("derived_greeter_hello"), 7L)
  reg$keyed_by("%id@%version")
  expect_true(any(startsWith(vapply(reg$providers("greeter"), function(p) p$key, ""), "derived_greeter_hello@")))
  expect_error(reg$keyed_by("%nonsense"), "guatiao_error")
  reg$close()
}))

case("retires a library and frees its key", with_examples({
  reg <- scanned()
  reg$retire("derived_greeter")
  expect_true(!("derived_greeter_hello" %in% ids(reg$providers("greeter"))))
  expect_true("hello_library_greeter" %in% ids(reg$providers("greeter")))
  again <- reg$scan_dir(LIBRARY_DIR, rules = "kind=greeter")
  expect_true(any(grepl("derived_greeter", unlist(again$loaded))))
  e <- expect_error(reg$retire("derived_greeter_hello"), "guatiao_error")
  expect_equal(e$status, "NotFound")
  reg$close()
}))

case("unloads only when the library agrees", with_examples({
  reg <- scanned()
  inst <- reg$create("derived_greeter_shouter", list(prefix = "hey"))
  e <- expect_error(reg$unload("derived_greeter"), "guatiao_error")
  expect_equal(e$status, "Busy")
  inst$close()
  reg$unload("derived_greeter")
  expect_true(!("derived_greeter" %in% ids(reg$libraries())))
  e <- expect_error(reg$unload("derived_greeter"), "guatiao_error")
  expect_equal(e$status, "NotFound")
  reg$close()
}))

case("collects a retired library once nothing of it is alive", with_examples({
  reg <- scanned()
  expect_true(is.null(reg$collect()))
  inst <- reg$create("derived_greeter_shouter", list(prefix = "hey"))
  reg$retire("derived_greeter")
  expect_true(is.null(reg$collect()))
  inst$close()
  expect_equal(reg$collect(), "derived_greeter")
  expect_true(is.null(reg$collect()))
  reg$close()
}))

case("refuses use once closed, and closes twice quietly", with_library({
  reg <- registry("r-tests", "0.1")
  reg$close()
  expect_error(reg$libraries(), "guatiao_closed")
  reg$close()
  expect_true(!reg$is_open())
  expect_true(!is_open(reg))
}))

case("serves libraries that come and go from a source file", with_examples({
  shelf <- build_c_source("r_shelf_a")
  if (is.null(shelf) || is.null(fixture())) {
    absent_greeter("c_source", "no C compiler: the source written in C is not built")
  } else {
    reg <- registry("r-sources", "0.1")
    reg$add_source_file(shelf, list(ids = list("shelf_a", "shelf_b")))
    expect_equal(length(reg$libraries()), 0)
    first <- reg$refresh()
    expect_equal(vapply(first$loaded, function(s) s$id, ""), c("shelf_a", "shelf_b"))
    expect_equal(count(reg$bind("shelf_a_counter", Counter)), 1)
    quiet <- reg$refresh()
    expect_true(all(lengths(quiet) == 0))
    fx("fx_shelf", shelf, "take", 1L)
    expect_equal(vapply(reg$refresh()$retired, function(s) s$id, ""), "shelf_b")
    reg$collect()
    expect_equal(fx("fx_shelf", shelf, "closed", 1L), 1L)
    fx("fx_shelf", shelf, "refuse", TRUE)
    fx("fx_shelf", shelf, "put", 2L)
    refused <- reg$refresh()$refused
    expect_equal(length(refused), 1)
    expect_equal(refused[[1]]$id, "shelf_c")
    expect_equal(refused[[1]]$why, "the shelf refuses, says C")
    reg$close()
  }
}))

case("tells a source's note once", with_examples({
  # The shelf written in C answers its configuration's `note` from its
  # table's `notes` slot.
  shelf <- build_c_source("r_shelf_note")
  if (is.null(shelf)) {
    absent_greeter("c_source", "no C compiler: the source written in C is not built")
  } else {
    reg <- registry("r-sources", "0.1")
    reg$add_source_file(shelf, list(ids = list(), note = "the shelf is dusty, says C"))
    notes <- reg$refresh()$notes
    # The settings given come first, then the shelf's own.
    expect_equal(length(notes), 3)
    expect_equal(vapply(notes, function(n) n$subject, ""), c("ids", "note", "shelf"))
    expect_equal(notes[[2]]$text, "note = \"the shelf is dusty, says C\" (no default)")
    expect_equal(notes[[2]]$detail, list(setting = "note", value = "\"the shelf is dusty, says C\""))
    expect_equal(notes[[3]]$text, "the shelf is dusty, says C")
    expect_equal(notes[[3]]$detail, list(said = "by C"))
    expect_true(nchar(notes[[3]]$source) > 0)
    expect_true(is.null(reg$refresh()$notes))
    reg$close()
  }
}))

case("refuses with the source's own words, and a file that is no source", with_examples({
  shelf <- build_c_source("r_shelf_b")
  if (is.null(shelf)) {
    absent_greeter("c_source", "no C compiler: the source written in C is not built")
  } else {
    reg <- registry("r-sources", "0.1")
    e <- expect_error(reg$add_source_file(shelf, list()), "guatiao_error")
    expect_true(grepl("'ids'", e$message, fixed = TRUE))
    reg$add_source_file(shelf, list(ids = list()))
    e <- expect_error(reg$add_source_file(shelf, list(ids = list())), "guatiao_error")
    expect_true(grepl("already added", e$message))
    e <- expect_error(reg$add_source_file(workspace_library("derived_greeter")), "guatiao_error")
    expect_equal(e$status, "WrongKind")
    e <- expect_error(reg$add_source_file(file.path(LIBRARY_DIR, "no-such-file")), "guatiao_error")
    expect_equal(e$status, "NotFound")
    reg$close()
  }
}))

case("answers a source file's settings before mapping it", with_examples({
  shelf <- build_c_source("r_shelf_c")
  if (is.null(shelf)) {
    absent_greeter("c_source", "no C compiler: the source written in C is not built")
  } else {
    reg <- registry("r-sources", "0.1")
    schema <- reg$source_file_settings(shelf)
    expect_true(!is.null(schema$properties$ids) && !is.null(schema$properties$import_dirs))
    e <- expect_error(reg$add_source_file(shelf, list()), "guatiao_error")
    expect_equal(e$status, "BadValue")
    expect_true(grepl("'ids'", e$message, fixed = TRUE))
    e <- expect_error(reg$source_file_settings(workspace_library("derived_greeter")), "guatiao_error")
    expect_equal(e$status, "WrongKind")
    e <- expect_error(reg$source_file_settings(file.path(LIBRARY_DIR, "no-such-file")), "guatiao_error")
    expect_equal(e$status, "NotFound")
    reg$close()
  }
}))

case("follows the files of a watched directory", with_examples({
  dir <- scratch("watched")
  watched <- file.path(dir, "watched")
  aside <- file.path(dir, "aside")
  dir.create(watched)
  dir.create(aside)
  reg <- registry("r-sources", "0.1")
  reg$watch_dir(watched, rules = "kind=greeter")
  expect_error(reg$watch_dir(watched), "guatiao_error")
  expect_equal(length(reg$refresh()$loaded), 0)
  copy <- file.path(watched, lib_file("hello_r_watched"))
  file.copy(workspace_library("hello_library"), copy)
  expect_equal(vapply(reg$refresh()$loaded, function(s) s$key, ""), "hello_library")
  # A mapped image cannot be deleted on Windows; moved aside, it is gone.
  file.rename(copy, file.path(aside, basename(copy)))
  expect_equal(vapply(reg$refresh()$retired, function(s) s$key, ""), "hello_library")
  expect_equal(length(reg$libraries()), 0)
  reg$close()
}))

# SHA-256 of a file as hex: base R from 4.5, else the platform's tool.
file_sha256 <- function(path) {
  if (exists("sha256sum", envir = asNamespace("tools"), inherits = FALSE)) {
    return(unname(get("sha256sum", envir = asNamespace("tools"))(path)))
  }
  out <- if (nzchar(Sys.which("sha256sum"))) system2("sha256sum", shQuote(path), stdout = TRUE)
    else system2("shasum", c("-a", "256", shQuote(path)), stdout = TRUE)
  sub(" .*", "", out[1L])
}

# The catalog library written in C, in a directory of its own, as a scan
# finds it; NULL without a compiler.
build_catalog_library <- function() {
  dir <- scratch("catalog")
  file <- build_c(file.path(C_CONSUMER, "catalog_library.c"), dir, "r_catalog_library", file = lib_file("r_catalog_library"))
  if (is.null(file)) NULL else list(dir = dir, file = file)
}

case("the catalog lists every provider of a directory and builds none", with_library({
  built <- build_catalog_library()
  if (is.null(built) || is.null(fixture())) {
    absent_greeter("c_catalog", "no C compiler: the catalog library is not built")
  } else {
    reg <- registry("catalog-host", "1.0")
    report <- reg$scan_dir(built$dir)
    expect_true(length(report$failed) == 0 && length(report$loaded) == 1)
    list_ <- reg$catalog()
    catalog <- setNames(list_, vapply(list_, function(e) e$id, ""))
    expect_equal(sort(names(catalog)), c("catalog_configured", "catalog_implied", "catalog_plain", "catalog_unavailable"))
    digest <- paste0("sha256:", file_sha256(built$file))

    configured <- catalog[["catalog_configured"]]
    expect_equal(unlist(configured$kinds), "counter")
    expect_equal(configured$display_name, "Configured, with a form")
    expect_equal(configured$version, "2.0")
    expect_equal(configured$library, "catalog_library")
    expect_equal(configured$library_version, "1.0")
    expect_equal(configured$digest, digest)
    expect_true(isTRUE(configured$available) && is.null(configured[["reason"]]))
    expect_equal(unlist(configured$config$required), c("host", "port"))
    expect_equal(configured$meta$form$sections[[1]]$title, "Network")

    implied <- catalog[["catalog_implied"]]
    expect_equal(implied$version, "1.0")
    expect_true(is.null(implied[["meta"]]))
    expect_true(isTRUE(implied$config$properties$token[["x-sensitive"]]))

    unavailable <- catalog[["catalog_unavailable"]]
    expect_true(identical(unavailable$available, FALSE))
    expect_equal(unavailable$reason, "no device here")
    expect_true(is.null(unavailable[["config"]]) && identical(unavailable$has_config, FALSE))
    expect_true(isTRUE(catalog[["catalog_plain"]]$available))

    # Listing asked the library for nothing: its count says so, and so does
    # its refusal of the first instance asked for afterwards.
    expect_equal(fx("fx_catalog_built", built$file), 0L)
    e <- expect_error(reg$create("catalog_configured", list(host = "localhost", port = 8080L)), "guatiao_error")
    expect_true(grepl("built nothing: the first create this library was asked", conditionMessage(e), fixed = TRUE),
      conditionMessage(e))
    expect_equal(fx("fx_catalog_built", built$file), 1L)
    reg$close()
  }
}))

case("a catalog names why a library has no digest", with_library({
  built <- build_catalog_library()
  if (is.null(built)) {
    absent_greeter("c_catalog", "no C compiler: the catalog library is not built")
  } else {
    reg <- registry("catalog-host", "1.0")
    reg$load_file(built$file)
    # Another file at the path, before anything asked: renaming a mapped
    # file works on every platform, where overwriting one does not.
    file.rename(built$file, file.path(built$dir, "moved_away.bin"))
    writeLines("not the library", built$file)
    catalog <- reg$catalog()
    expect_equal(length(catalog), 4L)
    for (entry in catalog) {
      expect_true(is.null(entry[["digest"]]))
      expect_equal(entry$digest_error, "the file changed since it was loaded")
    }
    reg$close()
  }
}))
