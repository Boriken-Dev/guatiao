\name{schema_of}
\alias{schema_of}
\alias{config_class}
\alias{field}
\alias{from_value}
\alias{redact}
\alias{unredact}
\alias{destinations_changed}
\alias{secret_places}
\alias{validate}
\title{Schemas from S4 classes, typed reading, checks and redaction}
\usage{
schema_of(type)
config_class(Class, ..., where = topenv(parent.frame()))
field(type, default, doc = "", ...)
from_value(x, type)
redact(schema, value, placeholder = "[redacted]", alloc = NULL)
unredact(schema, submitted, stored, placeholder = "[redacted]", alloc = NULL)
destinations_changed(schema, submitted, stored, placeholder = "[redacted]", alloc = NULL)
secret_places(schema, value, alloc = NULL)
validate(schema, value)
}
\arguments{
\item{type}{A class name or generator: an S4 class, or one of \code{"character"},
\code{"integer"}, \code{"numeric"}, \code{"logical"}, \code{"raw"},
\code{"list"}, \code{"ANY"}, \code{"Date"}, \code{"POSIXct"}, \code{"difftime"}.
For \code{field}, the slot's class.}
\item{Class}{The configuration class's name.}
\item{...}{For \code{config_class}, the fields, each a \code{field()}; for
\code{field}, further schema keywords (\code{minLength = 1}).}
\item{where}{The environment the class is defined in.}
\item{default}{The field's default: it is then optional, and the schema states it.}
\item{doc}{The field's \code{description}.}
\item{x}{A value, a view or R data.}
\item{schema, value}{Values, views or R data.}
\item{submitted, stored}{Values, views or R data: what a form returned, and the value it was made from.}
\item{placeholder}{What replaces each secret.}
\item{alloc}{The allocator the answer is built through.}
}
\value{
\code{schema_of}: the JSON Schema (2020-12) as a list. \code{config_class}: the
class generator, invisibly. \code{field}: a field description.
\code{from_value}: an object of \code{type}. \code{redact}, \code{unredact}: a new value.
\code{destinations_changed}: a data frame with a row per secret and the columns
\code{key} and \code{by}, both paths.
\code{secret_places}: a data frame with a row per place and the columns \code{key}, a
path, and \code{declared}, a logical.
\code{validate}: \code{NULL} when the schema accepts the value, else the
refusal as a list (\code{key}, \code{message}, \code{expected} or \code{known},
and for a refused value \code{keyword}, the JSON Schema keyword that refused, and
\code{limit}, its value in the schema), which never quotes the value.
}
\description{
A configuration is an S4 class: \code{schema_of} reads an object schema from
its slots, in order, every key it does not declare refused, a slot required
unless its prototype holds a value or \code{config_class} gave it a default; a
class union of a type with \code{NULL} may be null. \code{config_class} is
\code{setClass} that also records each field's default, \code{doc} and
keywords. \code{from_value} reads a value back as a type: integers exactly
(a fraction, an exponent or a value past an R integer refused), a missing key
the prototype's or \code{NULL} where allowed, keys a class does not declare
ignored; a refusal is a \code{guatiao_error} \code{BadValue} naming the path
(\code{at agent.port: want an integer, got string}).

\code{redact} replaces every field a schema marks (\code{x-sensitive} or
\code{writeOnly}) at any depth, and whatever the schema does not describe.

\code{unredact} is its write-back half: every such position of \code{submitted} that holds
\code{placeholder} takes the value at the same position in \code{stored}, and a secret retyped
is kept. \strong{A schema with no \code{x-destination} protects nothing}: whoever may submit
the form sends the stored password to a host of their choosing, so mark each host, port and
address \code{`x-destination` = TRUE} (\code{"origin"} for a URL whose path may change).
Positions pair by key and by the arm a variant selects; a list's elements by the field marked
\code{x-identity}. With no such field they pair by content: an element as redaction shows it,
so no secret counts, an undeclared key not counting, and a declared key left out, null or
empty, or holding its default being one and the same. A content one element of each list has
pairs them wherever they stand; one several have pairs each with its own place, only when those
places are the same in both lists, not counting an added one that holds no placeholder; then
one element left over on each side, at one place, pairs. Anything else pairs with nothing and
is refused: two entries edited in one call, or one moved and edited.

A placeholder bound by a destination that changed, appeared or was taken out, or with
nothing stored for it, is refused: a \code{guatiao_secrets_refused}, a
\code{guatiao_error} \code{BadValue} whose \code{refused} is a data frame of every secret
to type again, in the document's order: \code{key} its path (\code{relays[0].key}),
\code{by} the destination that changed (\code{relays[0].url}), \code{NA} where nothing is
stored. No value is in it.

\code{destinations_changed} answers the same data frame and refuses nothing: every secret a
changed destination binds, typed new or left alone, each name of a secret kept elsewhere
(\code{x-secret-name}) that is bound or changed, and each placeholder nothing is stored for.

\code{secret_places} answers where the secrets of \code{value} stand: every place
\code{redact} replaces, in the document's order, for a host that keeps secrets apart from
its settings. \code{key} is the path (\code{relays[0].key}), empty for the whole value;
\code{declared} is \code{TRUE} where the schema marks a secret there and \code{FALSE} where
nothing describes the value (an undeclared key, a value no arm takes, a map or a list where a
scalar is named), which the host may decide by a rule of its own. A null is a place, and a
secret that is a map or a list is one. No value is in it. A schema that is not a map is a
\code{guatiao_error}.
}
\examples{
if (nzchar(Sys.getenv("GUATIAO_LIBRARY"))) {
  config_class("ShouterConfig", prefix = field("character",
    doc = "What every greeting starts with.", minLength = 1), where = globalenv())
  str(schema_of("ShouterConfig"))
  from_value(list(prefix = "hey"), "ShouterConfig")@prefix
}
}
