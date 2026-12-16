# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Finding the library: one that was named and cannot be loaded is reported
# with its path and why, and nothing else is tried in its place.

case("a named library that cannot be loaded is reported with its path and reason, and no other is tried", {
  dir <- tempfile("gt-notlib-", tmpdir = scratch_root())
  dir.create(dir)
  on.exit(unlink(dir, recursive = TRUE), add = TRUE)
  file <- gt$.gt_filename("guatiao")
  writeLines("this is not a library", file.path(dir, file))
  script <- file.path(dir, "probe.R")
  writeLines(c("library(guatiao)",
    "e <- tryCatch(has_export('guatiao_value_map'), error = function(e) e)",
    "cat('CLASS', class(e)[1L], '\\n')",
    "cat('MESSAGE', conditionMessage(e), '\\n')",
    "cat('LOOKED', paste(e$looked, collapse = '|'), '\\n')"), script)
  rscript <- file.path(R.home("bin"), if (.Platform$OS.type == "windows") "Rscript.exe" else "Rscript")
  rlibs <- paste(.libPaths(), collapse = .Platform$path.sep)
  out <- withr_env(c(sprintf("R_LIBS=%s", rlibs), sprintf("GUATIAO_LIBRARY=%s", dir)),
    system2(rscript, shQuote(script), stdout = TRUE, stderr = FALSE))
  text <- paste(out, collapse = "\n")
  expect_true(grepl("CLASS guatiao_library_not_found", text, fixed = TRUE), "the error is the library's")
  message <- sub(".*MESSAGE", "", sub("LOOKED.*", "", text))
  expect_true(grepl(file, message, fixed = TRUE), "the message names the file it tried")
  expect_true(!grepl("lacks the export", text, fixed = TRUE), "a file that is no library is not one lacking an export")
  looked <- strsplit(trimws(sub(".*LOOKED", "", text)), "|", fixed = TRUE)[[1L]]
  expect_true(length(looked) == 1L && grepl(basename(dir), looked, fixed = TRUE), "only the named library was tried")
})
