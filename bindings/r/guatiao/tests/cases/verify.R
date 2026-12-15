# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# A registry's verified loading through the binding's own callback: a check
# over the exact bytes, refusing and accepting, and the race probe.

# The hash of a file, as the load report spells it: the check is shown the
# same bytes, so a test asks it rather than hashing here.
file_bytes <- function(path) readBin(path, "raw", file.size(path))

# The checked marker library and its replacement, each initialiser appending
# its id to the marker file; `library` is a copy of the checked one. NULL
# without a compiler or a checkout.
marker_pair <- function() {
  if (!HAVE_REPO) return(NULL)
  dir <- scratch("verify")
  marker <- file.path(dir, "marker.txt")
  build <- function(id) {
    build_c(file.path(C_CONSUMER, "ctor_marker.c"), dir, id, file = lib_file(id),
      defines = c(sprintf("MARKER_FILE=\\\"%s\\\"", marker), sprintf("MARKER_ID=\\\"%s\\\"", id)))
  }
  checked <- build("verified_checked")
  swapped <- build("verified_swapped")
  if (is.null(checked) || is.null(swapped)) return(NULL)
  library <- file.path(dir, paste0("library", .Platform$dynlib.ext))
  file.copy(checked, library)
  list(dir = dir, marker = marker, library = library, replacement = swapped)
}

ran <- function(marker) if (file.exists(marker)) scan(marker, what = "", quiet = TRUE) else character()

case("a refusing check over the C greeter loads nothing", with_library({
  greeter <- build_c_greeter()
  if (is.null(greeter)) return(skip_case("no C compiler"))
  file <- file.path(greeter, lib_file("c_greeter"))
  seen <- list()
  reg <- registry("r-verify-refuse", "1.0")
  reg$set_verify(function(f) {
    seen[[length(seen) + 1L]] <<- f
    stop("c_greeter is not pinned")
  })
  report <- reg$load_file(file)
  expect_true(grepl("c_greeter is not pinned", report$failed, fixed = TRUE))
  expect_true(grepl("^sha256:[0-9a-f]{64}$", report$digest))
  expect_equal(length(reg$libraries()), 0L)
  expect_equal(vapply(seen, function(f) f$role, ""), "library")
  expect_equal(seen[[1L]]$data, file_bytes(file))
  expect_equal(seen[[1L]]$digest, report$digest)
  expect_equal(basename(seen[[1L]]$path), lib_file("c_greeter"))
  reg$close()
}))

case("an accepting check over the C greeter loads it and the report says so", with_library({
  greeter <- build_c_greeter()
  if (is.null(greeter)) return(skip_case("no C compiler"))
  file <- file.path(greeter, lib_file("c_greeter"))
  seen <- character()
  reg <- registry("r-verify-accept", "1.0")
  reg$set_verify(function(f) {
    seen <<- f$digest
    TRUE
  })
  report <- reg$load_file(file)
  expect_equal(report$loaded$verified$digest, seen)
  expect_equal(length(report$loaded$verified$allowances), 0L)
  expect_true(length(reg$providers("greeter")) > 0L)
  reg$close()
}))

case("the race probe: the check replaces the file and the checked bytes map", with_library({
  p <- marker_pair()
  if (is.null(p)) return(skip_case("no C compiler"))
  checked_bytes <- file_bytes(p$library)
  replacement <- file_bytes(p$replacement)
  shown <- list()
  reg <- registry("r-verify-race", "1.0")
  reg$set_verify(function(f) {
    shown[[length(shown) + 1L]] <<- f$data
    # A copy is never held, so the swap succeeds on every platform.
    writeBin(replacement, f$path)
    TRUE
  }, placement = "copy", dir = file.path(p$dir, "copies"))
  report <- reg$load_file(p$library)
  expect_equal(report$loaded$id, "verified_checked")
  expect_equal(file_bytes(report$loaded$verified$copy), checked_bytes)
  expect_equal(length(shown), 1L)
  expect_equal(shown[[1L]], checked_bytes)
  expect_equal(file_bytes(p$library), replacement)
  expect_equal(ran(p$marker), "verified_checked")
  reg$close()
}))

case("the same swap with no check maps the replacement", with_library({
  p <- marker_pair()
  if (is.null(p)) return(skip_case("no C compiler"))
  file.copy(p$replacement, p$library, overwrite = TRUE)
  reg <- registry("r-verify-control", "1.0")
  report <- reg$load_file(p$library)
  expect_equal(report$loaded$id, "verified_swapped")
  expect_true(is.null(report$loaded$verified))
  expect_equal(ran(p$marker), "verified_swapped")
  reg$close()
}))

case("a refused library never runs and an accepted one does", with_library({
  p <- marker_pair()
  if (is.null(p)) return(skip_case("no C compiler"))
  reg <- registry("r-verify-marker", "1.0")
  reg$set_verify(function(f) FALSE)
  expect_true(!is.null(reg$load_file(p$library)$failed))
  reg$set_verify(function(f) stop(guatiao_error("BadValue", "bad bytes")))
  expect_true(grepl("bad bytes", reg$load_file(p$library)$failed, fixed = TRUE))
  expect_equal(length(ran(p$marker)), 0L)
  reg$set_verify(function(f) TRUE)
  expect_equal(reg$load_file(p$library)$loaded$id, "verified_checked")
  expect_equal(ran(p$marker), "verified_checked")
  reg$set_verify(NULL)
  reg$close()
}))

case("a setting the core cannot take is refused and changes nothing", with_library({
  reg <- registry("r-verify-bad", "1.0")
  live <- .Call(gt$C_verify_live)
  accept <- function(f) TRUE
  expect_error(reg$set_verify(accept, allow = "everything"), "guatiao_error")
  e <- expect_error(reg$set_verify(accept, placement = "copy"), "guatiao_error")
  expect_equal(e$status, "BadValue")
  expect_error(reg$set_verify(accept, placement = "nowhere"), "guatiao_error")
  expect_equal(.Call(gt$C_verify_live), live)
  reg$close()
}))

case("replacing the setting and closing the registry free the callback state", with_library({
  live <- .Call(gt$C_verify_live)
  reg <- registry("r-verify-release", "1.0")
  reg$set_verify(function(f) TRUE)
  reg$set_verify(function(f) TRUE)
  expect_equal(.Call(gt$C_verify_live) - live, 1L)
  reg$close()
  expect_equal(.Call(gt$C_verify_live) - live, 0L)
}))

case("the header names the placement, role and allowance codes", with_repo({
  text <- paste(readLines(repo_file("crates", "guatiao", "include", "guatiao.h"), warn = FALSE), collapse = "\n")
  m <- regmatches(text, gregexpr("#define GUATIAO_(VERIFY_ALLOW_[A-Z_]+|ROLE_[A-Z]+|PLACEMENT_[A-Z]+) [0-9]+", text))[[1L]]
  named <- setNames(as.integer(sub(".* ", "", m)), sub("#define GUATIAO_([A-Z_]+) .*", "\\1", m))
  expect_equal(sort(unname(named[grepl("^VERIFY_ALLOW_", names(named))])), c(1L, 2L, 4L, 8L))
  expect_equal(unname(named[c("ROLE_LIBRARY", "ROLE_SOURCE", "ROLE_IMPORT", "ROLE_FILE")]), 0:3)
  expect_equal(unname(named[c("PLACEMENT_HELD", "PLACEMENT_COPY")]), 0:1)
}))

# The guatiao-source-rhai build: GUATIAO_RHAI_SOURCE, else its debug build; NULL
# says why on stdout.
rhai_source <- function() {
  dir <- if (.Platform$OS.type == "windows" && R.version$arch == "x86_64") "x86_64-pc-windows-msvc/debug" else "debug"
  named <- Sys.getenv("GUATIAO_RHAI_SOURCE")
  if (!nzchar(named)) named <- repo_file("crates", "guatiao-source-rhai", "target", dir, lib_file("guatiao_source_rhai"))
  if (file.exists(named)) return(named)
  cat("skipping the Rhai source test: no guatiao-source-rhai build at", named, "(set GUATIAO_RHAI_SOURCE)\n")
  NULL
}

case("an answer other than exactly TRUE refuses, naming it", with_library({
  greeter <- build_c_greeter()
  if (is.null(greeter)) return(skip_case("no C compiler"))
  file <- file.path(greeter, lib_file("c_greeter"))
  answers <- list(list(NULL, "NULL"), list(FALSE, "FALSE"), list(1L, "1L"), list("TRUE", "\"TRUE\""),
    list(c(TRUE, TRUE), "c(TRUE, TRUE)"), list(NA, "NA"), list(c(a = TRUE), "c(a = TRUE)"))
  for (a in answers) {
    reg <- registry("r-verify-answer", "1.0")
    answer <- a[[1L]]
    reg$set_verify(function(f) answer)
    report <- reg$load_file(file)
    expect_true(grepl(paste0("the host's check answered ", a[[2L]], ", not TRUE"), report$failed, fixed = TRUE), a[[2L]])
    expect_equal(length(reg$libraries()), 0L)
    reg$close()
  }
  reg <- registry("r-verify-answer", "1.0")
  reg$set_verify(function(f) TRUE)
  expect_true(is.null(reg$load_file(file)$failed))
  reg$close()
}))

case("a check that calls its own registry is answered busy", with_library({
  greeter <- build_c_greeter()
  if (is.null(greeter)) return(skip_case("no C compiler"))
  file <- file.path(greeter, lib_file("c_greeter"))
  reg <- registry("r-verify-busy", "1.0")
  seen <- NULL
  reg$set_verify(function(f) {
    seen <<- tryCatch({ reg$set_priority("x", 1L); "answered" }, error = function(e) e)
    TRUE
  })
  reg$load_file(file)
  expect_true(inherits(seen, "guatiao_error") && identical(seen$status, "Busy"))
  reg$close()
}))

case("the Rhai source cannot load under a check bound to R's thread, and the script is never shown", with_library({
  if (!HAVE_REPO) return(skip_case("no checkout found: set GUATIAO_REPO"))
  source <- rhai_source()
  if (is.null(source)) return(skip_case("no guatiao-source-rhai build"))
  kinds <- repo_file("examples", "greeter_kind", "include", "greeter_kind.kinds.json")
  config <- list(dirs = list(repo_file("examples", "rhai_provider")), kinds = list(kinds))
  seen <- character()
  reg <- registry("r-verify-rhai", "1.0")
  reg$set_verify(function(f) {
    seen[length(seen) + 1L] <<- basename(f$path)
    TRUE
  })
  words <- tryCatch({
    reg$add_source_file(source, config)
    changed <- reg$refresh()
    paste(c(unlist(lapply(changed$refused, function(r) r$why)), as.character(length(changed$loaded))), collapse = " ")
  }, error = function(e) conditionMessage(e))
  expect_true(grepl("own thread", words, fixed = TRUE), words)
  expect_true(!any(grepl("\\.rhai$", seen)))
  expect_equal(length(reg$libraries()), 0L)
  reg$close()
}))
