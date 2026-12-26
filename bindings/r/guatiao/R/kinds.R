# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

# Kinds: a kind is a virtual S4 class plus a generic per slot, declared
# once with kind() from its C header; its remote is an S4 class extending
# it whose methods call the slots. The C glue builds a libffi call
# interface per slot, calls a table's slots with it, and serves R objects
# through closures that dispatch back here.

.gt_shapes <- c(string = 1L, bytes = 2L, bool = 3L, int8 = 4L, uint8 = 5L, int16 = 6L, uint16 = 7L,
  int32 = 8L, uint32 = 9L, int64 = 10L, uint64 = 11L, float = 12L, double = 13L, size = 14L, intptr = 15L,
  value = 20L, map = 21L, list = 22L)
.gt_lent_shapes <- c(value = 30L, map = 31L, list = 32L, bytes = 33L)
.gt_taken_shapes <- c(value = 40L, map = 41L, list = 42L)
.GT_LENT_OBJECT <- 34L
.GT_INT64_SHAPES <- c(10L, 11L, 14L, 15L)
.GT_TAKEN_OBJECT <- 44L
.GT_RET_OBJECT <- 50L

# A shape that wraps another: lent (the caller's, for the call) or taken
# (handed over with the call).
lent <- function(shape) structure(list(shape = shape), class = c("guatiao_lent", "guatiao_shape"))
taken <- function(shape) structure(list(shape = shape), class = c("guatiao_taken", "guatiao_shape"))
# A borrowed value that may be no value at all: NULL given is a null
# pointer, and the method receives NULL for one; a null value is value(NULL).
nullable <- function(shape) {
  if (!identical(shape, "value")) stop("nullable() takes \"value\", a borrowed value", call. = FALSE)
  structure(list(shape = shape), class = c("guatiao_nullable", "guatiao_shape"))
}
.GT_NULLABLE_VALUE <- 23L

method <- function(..., returns = NULL, required = FALSE, fallible = FALSE, sensitive = FALSE) {
  args <- list(...)
  if (length(args) && (is.null(names(args)) || any(!nzchar(names(args))))) {
    stop("every argument of a slot is named", call. = FALSE)
  }
  structure(list(args = args, returns = returns, required = isTRUE(required), fallible = isTRUE(fallible),
    sensitive = isTRUE(sensitive)), class = "guatiao_slot")
}

.gt_is_kind <- function(x) inherits(x, "guatiao_kind")

# The code of an argument shape, and the object kind it names, if any.
.gt_arg_code <- function(s, where) {
  if (.gt_is_kind(s)) stop(sprintf("%s: an object kind is passed lent(...) or taken(...)", where), call. = FALSE)
  if (inherits(s, "guatiao_lent")) {
    if (.gt_is_kind(s$shape)) {
      if (!s$shape$object) stop(sprintf("%s: %s is not an object kind", where, s$shape$name), call. = FALSE)
      return(list(code = .GT_LENT_OBJECT, kind = s$shape))
    }
    code <- .gt_lent_shapes[s$shape]
  } else if (inherits(s, "guatiao_taken")) {
    if (.gt_is_kind(s$shape)) {
      if (!s$shape$object) stop(sprintf("%s: %s is not an object kind", where, s$shape$name), call. = FALSE)
      return(list(code = .GT_TAKEN_OBJECT, kind = s$shape))
    }
    code <- .gt_taken_shapes[s$shape]
  } else if (inherits(s, "guatiao_nullable")) {
    code <- .GT_NULLABLE_VALUE
  } else {
    code <- .gt_shapes[s]
  }
  if (length(code) != 1L || is.na(code)) stop(sprintf("%s: no such shape", where), call. = FALSE)
  list(code = unname(code), kind = NULL)
}

.gt_ret_code <- function(s, where) {
  if (is.null(s)) return(list(code = 0L, kind = NULL))
  if (.gt_is_kind(s)) {
    if (!s$object) stop(sprintf("%s: %s is not an object kind", where, s$name), call. = FALSE)
    return(list(code = .GT_RET_OBJECT, kind = s))
  }
  code <- .gt_shapes[s]
  if (length(s) != 1L || is.na(code) || s == "bytes") stop(sprintf("%s: no such answer shape", where), call. = FALSE)
  list(code = unname(code), kind = NULL)
}

# What #[guatiao::kind] and the library's description reader refuse to
# declare: a slot named header, two arguments of one slot with one name,
# bytes written in place on a kind that is not an object kind, and an
# object passed or answered on a slot that cannot fail (its table is
# checked where it arrives).
.gt_check_slot <- function(kind, n, s, object) {
  at <- sprintf("%s.%s", kind, n)
  if (n == "header") stop(sprintf("%s: the table's first field is its header; name the slot otherwise", at), call. = FALSE)
  twice <- names(s$args)[duplicated(names(s$args))]
  if (length(twice)) stop(sprintf("%s: an argument names %s a second time", at, twice[[1L]]), call. = FALSE)
  for (a in names(s$args)) {
    shape <- s$args[[a]]
    where <- sprintf("%s(%s)", at, a)
    wrapped <- inherits(shape, c("guatiao_lent", "guatiao_taken"))
    if (wrapped && identical(shape$shape, "bytes") && !object) {
      stop(sprintf("%s: bytes written in place cross on an object kind only", where), call. = FALSE)
    }
    if (wrapped && .gt_is_kind(shape$shape) && !s$fallible) {
      stop(sprintf("%s: an object crosses on a fallible slot only", where), call. = FALSE)
    }
  }
  if (.gt_is_kind(s$returns) && !s$fallible) {
    stop(sprintf("%s answer: an object crosses on a fallible slot only", at), call. = FALSE)
  }
}

.gt_camel <- function(name) {
  parts <- strsplit(name, "[_-]")[[1L]]
  paste0(toupper(substring(parts, 1, 1)), substring(parts, 2), collapse = "")
}

.gt_kind_var <- function(class) paste0(".__guatiao_kind_", class)

kind <- function(name, floor_hash, ..., object = FALSE, class = .gt_camel(name), int64 = "auto",
                 where = topenv(parent.frame()), slots = list()) {
  for (arg in c("name", "floor_hash", "object", "class", "int64", "where")) {
    val <- switch(arg,
      name = if (!missing(name)) name,
      floor_hash = if (!missing(floor_hash)) floor_hash,
      object = object,
      class = if (!missing(class)) class,
      int64 = int64,
      where = where)
    if (inherits(val, "guatiao_slot")) {
      stop(sprintf("cannot pass a method() as %s; pass such a slot in slots = list(...)", arg), call. = FALSE)
    }
  }
  .gt_int64_code(int64)
  if (inherits(slots, "guatiao_slot") || !is.list(slots)) stop("slots is a list of named method()s", call. = FALSE)
  slots <- c(list(...), slots)
  if (length(slots) && (is.null(names(slots)) || any(!nzchar(names(slots))))) {
    stop("every slot is named", call. = FALSE)
  }
  dup <- names(slots)[duplicated(names(slots))]
  if (length(dup)) stop(sprintf("%s: slot %s is declared twice", name, dup[[1L]]), call. = FALSE)
  for (s in slots) if (!inherits(s, "guatiao_slot")) stop("each slot is a method()", call. = FALSE)
  if (object && "destroy" %in% names(slots)) stop("destroy is an object kind's own end, a remote's destroy()", call. = FALSE)
  # A kind is declared here with no description to check, and without the library.
  if (!length(slots)) stop(sprintf("%s: a kind needs at least one slot; an empty table serves nothing", name), call. = FALSE)
  for (n in names(slots)) .gt_check_slot(name, n, slots[[n]], isTRUE(object))
  spec <- new.env(parent = emptyenv())
  spec$name <- name
  spec$floor_hash <- as.numeric(floor_hash)
  spec$object <- isTRUE(object)
  spec$class <- class
  spec$int64 <- int64
  spec$remote_class <- paste0(class, "Remote")
  spec$where <- where
  spec$slots <- slots
  spec$codes <- lapply(names(slots), function(n) {
    s <- slots[[n]]
    args <- lapply(names(s$args), function(a) .gt_arg_code(s$args[[a]], sprintf("%s.%s(%s)", name, n, a)))
    list(args = args, ret = .gt_ret_code(s$returns, sprintf("%s.%s", name, n)))
  })
  names(spec$codes) <- names(slots)
  spec$ptr <- NULL
  class(spec) <- "guatiao_kind"

  methods::setClass(class, representation("VIRTUAL"), where = where)
  for (n in names(slots)) {
    formals <- c(alist(self = ), sapply(names(slots[[n]]$args), function(a) quote(expr = ), simplify = FALSE))
    def <- eval(call("function", as.pairlist(formals), call("standardGeneric", n)))
    existing <- if (exists(n, envir = where, inherits = FALSE)) get(n, envir = where, inherits = FALSE) else NULL
    if (methods::is(existing, "standardGeneric")) {
      if (!identical(names(formals(existing)), names(formals))) {
        stop(sprintf("%s is already a generic here with other arguments: two kinds of one package share a slot name only with the same arguments", n), call. = FALSE)
      }
    } else {
      tryCatch(
        methods::setGeneric(n, def, signature = "self", where = where),
        error = function(e) {
          if (!exists(n, envir = asNamespace("base"), inherits = FALSE)) stop(e)
          pkg <- methods::getPackageName(where, create = FALSE)
          if (!nzchar(pkg)) pkg <- ".GlobalEnv"
          g <- methods::makeGeneric(n, def, fdefault = NULL, package = pkg, signature = "self")
          assign(n, g, envir = where)
        }
      )
    }
  }
  methods::setClass(spec$remote_class, contains = c(class, methods::className("guatiao_remote", "guatiao")),
    where = where)
  i <- 0L
  for (n in names(slots)) {
    i <- i + 1L
    arg_names <- names(slots[[n]]$args)
    formals <- c(alist(self = ), sapply(arg_names, function(a) quote(expr = ), simplify = FALSE))
    body <- call("call_slot", quote(self), i, as.call(c(list(as.name("list")), lapply(arg_names, as.name))))
    body[[1L]] <- quote(guatiao::call_slot)
    methods::setMethod(n, spec$remote_class, eval(call("function", as.pairlist(formals), body)), where = where)
  }
  assign(.gt_kind_var(class), spec, envir = where)
  # A kind declared in an environment that is no package (what kinds_of
  # declares in) is found by its class name: S4 class names are global.
  if (!isNamespace(where) && !identical(where, globalenv())) .gt_state$class_kinds[[class]] <- spec
  invisible(spec)
}

# ---- a kind read from its description ----------------------------------------

.gt_described_scalars <- c(bool = "bool", i8 = "int8", u8 = "uint8", i16 = "int16", u16 = "uint16",
  i32 = "int32", u32 = "uint32", i64 = "int64", u64 = "uint64", f32 = "float", f64 = "double",
  usize = "size", isize = "intptr")

.gt_described_arg <- function(a, made, where) {
  ty <- a$type
  pass <- if (is.null(a$pass)) "" else a$pass
  if (!is.null(ty) && ty %in% names(.gt_described_scalars)) return(unname(.gt_described_scalars[ty]))
  if (identical(ty, "str")) return("string")
  if (identical(ty, "bytes")) return("bytes")
  if (identical(ty, "bytes_mut")) return(lent("bytes"))
  # A bytes_mut of records: .gt_only_rust_and_c keeps its kind from being made.
  if (identical(ty, "records")) stop(sprintf("%s: records cross from Rust and C only", where), call. = FALSE)
  if (identical(ty, "object")) {
    if (!pass %in% c("taken", "lent")) stop(sprintf("%s: an object is passed taken or lent", where), call. = FALSE)
    k <- made[[a$kind]]
    return(if (pass == "taken") taken(k) else lent(k))
  }
  if (is.null(ty) || !ty %in% c("value", "map", "list")) {
    stop(sprintf("%s: %s is no argument type", where, deparse(ty)), call. = FALSE)
  }
  if (pass == "borrowed") return(if (isTRUE(a$nullable)) nullable(ty) else ty)
  if (pass == "taken") return(taken(ty))
  if (pass == "lent") return(lent(ty))
  stop(sprintf("%s: a %s is passed borrowed, taken or lent", where, ty), call. = FALSE)
}

.gt_described_answer <- function(a, made, where) {
  if (is.null(a)) return(NULL)
  ty <- a$type
  if (!is.null(ty) && ty %in% names(.gt_described_scalars)) return(unname(.gt_described_scalars[ty]))
  if (identical(ty, "text")) return("string")
  if (!is.null(ty) && ty %in% c("value", "map", "list")) return(ty)
  if (identical(ty, "object")) return(made[[a$kind]])
  stop(sprintf("%s: an answer cannot be %s", where, deparse(ty)), call. = FALSE)
}

# Every kind a slot of `k` names, in order.
.gt_named_kinds <- function(k) {
  out <- character()
  for (s in k$slots) {
    for (one in c(s$args, list(s$answer))) {
      if (identical(one$type, "object")) out <- c(out, one$kind)
    }
  }
  out
}

# Why only Rust and C carry each kind of `kinds` that they alone do, by
# name, in the core's words: a slot of it takes records, the caller's
# records written in place as a bytes_mut is ("slot `pull` takes records
# (`Unit`), which only Rust and C carry"), or a slot of it takes or answers
# an object of such a kind ("`converter` opens a `run`: " then the other's
# reason), whatever the path between the two. Records where none crosses
# are an error.
.gt_only_rust_and_c <- function(kinds) {
  why <- list()
  for (k in kinds) {
    for (s in k$slots) {
      for (j in seq_along(s$args)) {
        a <- s$args[[j]]
        if (!identical(a$type, "records")) next
        at <- sprintf("%s.%s argument %d", k$name, s$name, j - 1L)
        if (!isTRUE(k$object)) stop(sprintf("%s: records cross on an object kind only", at), call. = FALSE)
        if (!isTRUE(s$fallible)) stop(sprintf("%s: records cross on a fallible slot only", at), call. = FALSE)
        if (is.null(why[[k$name]])) {
          why[[k$name]] <- sprintf("slot `%s` takes records (`%s`), which only Rust and C carry", s$name, a$record)
        }
      }
    }
  }
  changed <- TRUE
  while (changed) {
    changed <- FALSE
    for (k in kinds) {
      if (!is.null(why[[k$name]])) next
      for (other in .gt_named_kinds(k)) {
        if (other != k$name && !is.null(why[[other]])) {
          why[[k$name]] <- sprintf("`%s` opens a `%s`: %s", k$name, other, why[[other]])
          changed <- TRUE
          break
        }
      }
    }
  }
  why
}

kinds_of <- function(document, known = list(), class = .gt_camel, where = new.env()) {
  if (is.character(document)) document <- .Call(C_kind_document_read, document)
  if (inherits(document, "guatiao_node")) document <- value_data(document)
  if (!is.list(document) || is.null(document$kinds)) {
    stop("a kinds document is {\"kinds\": [...]}", call. = FALSE)
  }
  # R lays a table out as the kind was born: a kind that grew is refused
  # before anything is made.
  for (k in document$kinds) {
    if (!is.null(k$generations) || any(vapply(k$slots, function(s) !is.null(s$since), logical(1)))) {
      stop(sprintf("the kind %s grew: its description gives `since` or `generations`, which R does not read, so R declares no kind that grew",
        k$name), call. = FALSE)
    }
  }
  # A kind only Rust and C carry is left out, with a warning saying why;
  # the document's other kinds are made.
  refused <- .gt_only_rust_and_c(document$kinds)
  for (name in sort(names(refused))) {
    warning(sprintf("the kind %s is not made in R: %s", name, refused[[name]]), call. = FALSE)
  }
  kinds <- Filter(function(k) is.null(refused[[k$name]]), document$kinds)
  by_name <- list()
  for (k in kinds) {
    if (!is.character(k$name) || !nzchar(k$name)) stop("a kind without a name", call. = FALSE)
    if (!is.null(by_name[[k$name]])) stop(sprintf("the document describes %s twice", k$name), call. = FALSE)
    by_name[[k$name]] <- k
  }
  made <- list()
  for (k in known) made[[k$name]] <- k
  making <- character()
  make <- function(name) {
    if (!is.null(made[[name]])) return(invisible())
    if (name %in% making) {
      stop(sprintf("%s refers to itself through its slots, which a description cannot load here", name), call. = FALSE)
    }
    k <- by_name[[name]]
    making <<- c(making, name)
    for (named in .gt_named_kinds(k)) {
      if (!is.null(by_name[[named]])) {
        make(named)
      } else if (is.null(made[[named]])) {
        stop(sprintf("%s: no kind %s in the document or among the known kinds", name, named), call. = FALSE)
      }
    }
    making <<- setdiff(making, name)
    slots <- list()
    for (s in k$slots) {
      at <- sprintf("%s.%s", name, s$name)
      args <- list()
      for (a in s$args) args[[a$name]] <- .gt_described_arg(a, made, sprintf("%s(%s)", at, a$name))
      slots[[s$name]] <- do.call(method, c(args, list(returns = .gt_described_answer(s$answer, made, at),
        required = isTRUE(s$required), fallible = isTRUE(s$fallible), sensitive = isTRUE(s$sensitive))))
    }
    made[[name]] <<- kind(name, k$floor_hash, object = isTRUE(k$object), class = class(name),
      where = where, slots = slots)
  }
  for (k in kinds) make(k$name)
  out <- lapply(kinds, function(k) made[[k$name]])
  names(out) <- vapply(kinds, function(k) k$name, character(1))
  out
}

print.guatiao_kind <- function(x, ...) {
  cat(sprintf("<guatiao kind %s (%s), %d slots%s>\n", x$name, x$class, length(x$slots),
    if (x$object) ", an object kind" else ""))
  invisible(x)
}

# The kind a class name declares, found where the class was defined.
.gt_kind_of_class <- function(class) {
  if (exists(class, envir = .gt_state$class_kinds, inherits = FALSE)) return(get(class, envir = .gt_state$class_kinds))
  def <- methods::getClassDef(class)
  if (is.null(def)) return(NULL)
  env <- .gt_class_env(def)
  var <- .gt_kind_var(def@className)
  if (exists(var, envir = env, inherits = FALSE)) get(var, envir = env, inherits = FALSE) else NULL
}

# The generic a slot dispatches to (an object kind's own end is `destroy()`, not a slot).
.gt_generic <- function(kind, i) {
  n <- names(kind$slots)[i]
  get(n, envir = kind$where, mode = "function")
}

# The int64 option a kind was declared with: "auto" when its description
# carries none.
.gt_kind_int64 <- function(kind) if (is.null(kind$int64)) "auto" else kind$int64

# The C description of a kind, built once a session.
.gt_kind_ptr <- function(kind) {
  if (is.null(kind$ptr) || !.Call(C_xptr_live, kind$ptr)) {
    codes <- kind$codes
    kind$ptr <- .Call(C_kind_new, kind$name, kind$floor_hash, kind$object,
      lapply(codes, function(c) vapply(c$args, function(a) a$code, integer(1))),
      vapply(codes, function(c) c$ret$code, integer(1)),
      vapply(kind$slots, function(s) s$fallible, logical(1)),
      vapply(kind$slots, function(s) s$required, logical(1)),
      vapply(kind$slots, function(s) isTRUE(s$sensitive), logical(1)),
      lapply(codes, function(c) lapply(c$args, function(a) if (is.null(a$kind)) NULL else .gt_kind_ptr(a$kind))),
      as.character(names(kind$slots)),
      lapply(kind$slots, function(s) as.character(names(s$args))),
      .gt_int64_code(.gt_kind_int64(kind)))
  }
  kind$ptr
}

# What a kind's table is: its size in bytes with every slot, which is
# also the smallest table a remote accepts.
.gt_kind_sizes <- function(kind) {
  n <- length(kind$slots) + if (kind$object) 1L else 0L
  word <- .Machine$sizeof.pointer
  c(full = 8 + word * n, floor = 8 + word * n)
}

# ---- remotes -----------------------------------------------------------------

methods::setClass("guatiao_remote", representation("VIRTUAL", handle = "externalptr", keep = "ANY"))

.gt_remote <- function(kind, handle, keep = NULL) {
  methods::new(kind$remote_class, handle = handle, keep = keep)
}

.gt_remote_kind <- function(x) .gt_kind_of_class(sub("Remote$", "", class(x)[1L]))

bind_table <- function(kind, table, size, ctx, keep = NULL) {
  if (!.gt_is_kind(kind)) stop("kind is a kind()", call. = FALSE)
  .gt_remote(kind, .Call(C_remote_new, .gt_kind_ptr(kind), table, as.numeric(size), ctx, FALSE), keep)
}

has_slot <- function(remote, slot) {
  kind <- .gt_remote_kind(remote)
  i <- match(slot, names(kind$slots))
  if (is.na(i)) stop(sprintf("the %s kind has no slot %s", kind$name, slot), call. = FALSE)
  .Call(C_remote_has, remote@handle, i)
}

.gt_keep_open <- function(keep) {
  if (is.null(keep)) return(invisible(TRUE))
  if (!is_open(keep)) .gt_closed()
  invisible(TRUE)
}

# Calls slot `i` (from 1, in the kind's order) of a remote with `args`, the
# slot's arguments in order. The primitive every remote method calls.
call_slot <- function(self, i, args, int64 = NULL) {
  .gt_drain()
  .gt_keep_open(self@keep)
  kind <- .gt_remote_kind(self)
  mode <- .gt_int64_code(if (is.null(int64)) .gt_kind_int64(kind) else int64)
  codes <- kind$codes[[i]]
  handed <- character()
  lent_ids <- character()
  buffers <- list()
  for (j in seq_along(codes$args)) {
    a <- codes$args[[j]]
    if (a$code == 33L) {
      if (!inherits(args[[j]], "guatiao_buffer")) stop(sprintf("argument %d is a byte_buffer()", j), call. = FALSE)
      buffers[[as.character(j)]] <- args[[j]]
      args[[j]] <- args[[j]]$data
    } else if (a$code == .GT_TAKEN_OBJECT || a$code == .GT_LENT_OBJECT) {
      parts <- .gt_object_parts(a$kind, args[[j]])
      if (!is.null(parts$id)) {
        if (a$code == .GT_TAKEN_OBJECT) handed <- c(handed, parts$id) else lent_ids <- c(lent_ids, parts$id)
      }
      args[[j]] <- parts
    }
  }
  on.exit(for (id in lent_ids) .gt_release(id, end = FALSE), add = TRUE)
  out <- tryCatch(.Call(C_remote_call, self@handle, i, args, mode), error = function(e) e)
  if (inherits(out, "error")) {
    # A call that never reached the table leaves what it would have handed over here.
    if (!isTRUE(out$called)) for (id in handed) .gt_release(id, end = FALSE)
    stop(out)
  }
  if (length(buffers)) {
    for (j in names(buffers)) buffers[[j]]$data <- out[[2L]][[as.integer(j)]]
    out <- out[[1L]]
  }
  if (codes$ret$code == .GT_RET_OBJECT) {
    return(.gt_remote(codes$ret$kind, .Call(C_remote_new, .gt_kind_ptr(codes$ret$kind), out[[1L]], out[[2L]],
      out[[3L]], TRUE), NULL))
  }
  if (codes$ret$code %in% c(20L, 21L, 22L) || (codes$ret$code == 1L && isTRUE(kind$slots[[i]]$sensitive))) {
    return(.gt_root(out))
  }
  out
}

destroy <- function(x, ...) UseMethod("destroy")

destroy.guatiao_remote <- function(x, ...) {
  .Call(C_remote_close, x@handle)
  invisible(NULL)
}

# ---- serving R objects -------------------------------------------------------------

.gt_state$objects <- new.env(parent = emptyenv())
.gt_state$class_kinds <- new.env(parent = emptyenv())
.gt_state$next_id <- 0
.gt_state$tables <- new.env(parent = emptyenv())

.gt_hold <- function(obj) {
  .gt_state$next_id <- .gt_state$next_id + 1
  id <- format(.gt_state$next_id, scientific = FALSE)
  assign(id, obj, envir = .gt_state$objects)
  id
}

.gt_ctx_of <- function(id) 65536 + 16 * as.numeric(id)

.gt_has_destroy <- function(obj) {
  cls <- class(obj)[1L]
  isTRUE(tryCatch(methods::existsMethod("destroy", cls) || methods::hasMethod("destroy", cls), error = function(e) FALSE)) ||
    !is.null(utils::getS3method("destroy", cls, optional = TRUE))
}

# Lets go of a held object, running its destroy() hook when `end`.
.gt_release <- function(id, end = TRUE) {
  if (!exists(id, envir = .gt_state$objects, inherits = FALSE)) return(invisible(FALSE))
  obj <- get(id, envir = .gt_state$objects, inherits = FALSE)
  rm(list = id, envir = .gt_state$objects)
  if (end && .gt_has_destroy(obj)) {
    tryCatch(destroy(obj), error = function(e) .gt_warn(sprintf("destroy failed: %s", conditionMessage(e))))
  }
  invisible(TRUE)
}

.gt_warn <- function(message) {
  w <- getOption("guatiao.warn")
  if (is.function(w)) w(message) else message("guatiao: ", message)
}

live_objects <- function() {
  .gt_drain()
  length(ls(.gt_state$objects, all.names = TRUE))
}

# Destroys a library's thread asked for, which waited for R's thread.
.gt_drain <- function() {
  for (id in .Call(C_pending_destroys)) .gt_release(format(id, scientific = FALSE), end = TRUE)
  invisible(NULL)
}

# The table serving `kind` for objects of `class`: a slot for each generic
# the class has a method of, null for the rest; built once a session.
.gt_table_for <- function(kind, class, refuse_missing = TRUE) {
  key <- paste(kind$name, kind$class, class, sep = "\r")
  t <- .gt_state$tables[[key]]
  if (!is.null(t) && .Call(C_xptr_live, t)) return(t)
  has <- vapply(seq_along(kind$slots), function(i) {
    isTRUE(methods::hasMethod(names(kind$slots)[i], class, where = kind$where))
  }, logical(1))
  required <- vapply(kind$slots, function(s) s$required, logical(1))
  if (refuse_missing && any(required & !has)) {
    stop(sprintf("%s has no method of %s, which the %s kind requires", class,
      paste(names(kind$slots)[required & !has], collapse = ", "), kind$name), call. = FALSE)
  }
  t <- .Call(C_served_table, .gt_kind_ptr(kind), kind, has)
  assign(key, t, envir = .gt_state$tables)
  t
}

# What a C caller is given for an object of an object kind: a remote this
# side owns (handed over or lent as it is), or an R object served by a
# table of the kind: list(table, size, ctx, id, handle).
.gt_object_parts <- function(kind, x) {
  if (methods::is(x, "guatiao_remote")) {
    return(list(table = NULL, size = 0, ctx = NULL, id = NULL, handle = x@handle))
  }
  if (!isS4(x)) stop(sprintf("an object of the %s kind is an S4 or Reference Class object", kind$name), call. = FALSE)
  table <- .gt_table_for(kind, class(x)[1L])
  id <- .gt_hold(x)
  list(table = table, size = .gt_kind_sizes(kind)[["full"]], ctx = .gt_ctx_of(id), id = id, handle = NULL)
}

.gt_release_id <- function(id) .gt_release(format(id, scientific = FALSE), end = TRUE)

.gt_raise_called <- function(status, message) {
  e <- guatiao_error(as.integer(status), message)
  e$called <- TRUE
  stop(e)
}

# A buffer a lent-bytes slot writes: an environment holding `data`, so a
# call can change it in place.
byte_buffer <- function(n = 0L, data = raw(n)) {
  b <- new.env(parent = emptyenv())
  b$data <- as.raw(data)
  class(b) <- "guatiao_buffer"
  b
}

.gt_buffer_of <- function(data) byte_buffer(data = data)

length.guatiao_buffer <- function(x) length(x$data)
as.raw.guatiao_buffer <- function(x) x$data
`[.guatiao_buffer` <- function(x, i) x$data[i]
`[<-.guatiao_buffer` <- function(x, i, value) {
  d <- x$data
  if (max(i) > length(d)) stop("a buffer does not grow", call. = FALSE)
  d[i] <- as.raw(value)
  x$data <- d
  x
}
print.guatiao_buffer <- function(x, ...) {
  cat(sprintf("<guatiao buffer of %d bytes>\n", length(x$data)))
  invisible(x)
}

# Called by a served slot, on R's thread, inside a protected evaluation:
# finds the object, calls the generic, writes the answer.
.gt_dispatch <- function(kind, i, ctx, args, out) {
  id <- format((ctx - 65536) / 16, scientific = FALSE)
  obj <- if (ctx >= 65536 && (ctx - 65536) %% 16 == 0) .gt_state$objects[[id]] else NULL
  codes <- kind$codes[[i]]
  for (j in seq_along(codes$args)) {
    a <- codes$args[[j]]
    if (a$code == .GT_TAKEN_OBJECT || a$code == .GT_LENT_OBJECT) args[[j]] <- .gt_remote(a$kind, args[[j]], NULL)
    else if (a$code %in% c(20L, 21L, 22L, 30L, 31L, 32L)) args[[j]] <- .gt_node(args[[j]], list())
    else if (a$code == .GT_NULLABLE_VALUE && !is.null(args[[j]])) args[[j]] <- .gt_node(args[[j]], list())
    else if (a$code %in% c(40L, 41L, 42L)) args[[j]] <- .gt_root(args[[j]])
  }
  if (is.null(obj)) return(list(12L, "the object was released"))
  answer <- tryCatch({
    result <- do.call(.gt_generic(kind, i), c(list(obj), args))
    ret <- kind$codes[[i]]$ret
    if (ret$code == .GT_RET_OBJECT) result <- .gt_object_parts(ret$kind, result)
    .Call(C_answer, out, result)
    list(0L, "")
  }, guatiao_error = function(e) list(as.integer(e$code), e$message),
  error = function(e) list(100L, conditionMessage(e)))
  # What a method left in a lent buffer goes back to the caller's.
  bufs <- lapply(seq_along(codes$args), function(j) {
    if (codes$args[[j]]$code == 33L && inherits(args[[j]], "guatiao_buffer")) args[[j]]$data else NULL
  })
  c(answer, list(bufs))
}
