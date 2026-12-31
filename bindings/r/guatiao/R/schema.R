# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Redaction and schema checks, through guatiao.

# ---- schemas ----------------------------------------------------------------------

redact <- function(schema, value, placeholder = "[redacted]", alloc = NULL) {
  .gt_root(.Call(C_redact, schema, value, enc2utf8(placeholder), alloc))
}

unredact <- function(schema, submitted, stored, placeholder = "[redacted]", alloc = NULL) {
  back <- .Call(C_unredact, schema, submitted, stored, enc2utf8(placeholder), alloc)
  if (is.list(back)) .gt_secrets_refused(.gt_bounds(back))
  .gt_root(back)
}

destinations_changed <- function(schema, submitted, stored, placeholder = "[redacted]", alloc = NULL) {
  .gt_bounds(.Call(C_destinations_changed, schema, submitted, stored, enc2utf8(placeholder), alloc))
}

# Where the secrets of `value` stand, a row each: `key` the path, empty for the
# whole value, and `declared` FALSE where nothing describes the value there.
secret_places <- function(schema, value, alloc = NULL) {
  found <- .Call(C_secret_places, schema, value, alloc)
  data.frame(key = vapply(found, function(p) p$key, ""),
    declared = vapply(found, function(p) p$declared, NA), stringsAsFactors = FALSE)
}

# The [{key, by}] a refusal or a comparison wrote, a row each; `by` is NA
# where nothing is stored for the placeholder.
.gt_bounds <- function(found) {
  data.frame(key = vapply(found, function(b) b$key, ""),
    by = vapply(found, function(b) if (is.null(b$by)) NA_character_ else b$by, ""), stringsAsFactors = FALSE)
}

.gt_secrets_refused <- function(refused) {
  why <- ifelse(is.na(refused$by), "(nothing is stored for it)", sprintf("('%s' changed)", refused$by))
  stop(structure(class = c("guatiao_secrets_refused", "guatiao_error", "error", "condition"),
    list(message = paste("these secrets have to be typed again:",
      paste(sprintf("'%s' %s", refused$key, why), collapse = ", ")), call = NULL,
      status = "BadValue", code = 7L, refused = refused)))
}

validate <- function(schema, value) .Call(C_schema_validate, schema, value)
