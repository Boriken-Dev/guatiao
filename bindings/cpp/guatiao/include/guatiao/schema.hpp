// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// guatiao for C++: checking a value against a schema, hiding its secrets,
// and layering one configuration over another. A schema is a value (JSON
// Schema 2020-12). Part of <guatiao/guatiao.hpp>.

#ifndef GUATIAO_SCHEMA_HPP
#define GUATIAO_SCHEMA_HPP

#include <guatiao/value.hpp>

namespace guatiao {
inline namespace GUATIAO_ABI {

namespace detail {

/// An error whose detail is the map a call wrote, its message the map's
/// `message` when it has one.
inline ::guatiao::error with_detail(guatiao_status s, guatiao_value& d, const char* fallback) {
  std::string message = fallback;
  view dv(&d);
  if (auto m = dv.find("message").string()) message = std::string(*m);
  return ::guatiao::error(static_cast<status>(s), std::move(message), d);
}

}  // namespace detail

/// Whether `schema` accepts `config`. A refusal is BAD_VALUE with the
/// map <guatiao.h> describes as its detail (`key`, then `expected` with
/// `keyword` and `limit`, or `known`, and `message`): never the refused
/// value itself.
inline result<void> try_validate(view schema, view config) {
  guatiao_value err = detail::blank();
  guatiao_status s = guatiao_schema_validate(schema.raw(), config.raw(), default_alloc(), &err);
  if (s == GUATIAO_OK) {
    guatiao_value_free(&err);
    return {};
  }
  return detail::with_detail(s, err, "the value does not fit its schema");
}

/// A copy of `v` with every value its schema marks secret (`x-sensitive`,
/// `writeOnly`), and everything the schema does not describe, replaced by
/// the string `placeholder`.
inline result<value> try_redact(view schema, view v, std::string_view placeholder,
                                const guatiao_alloc* alloc = default_alloc()) {
  guatiao_value out = detail::blank();
  guatiao_status s = guatiao_schema_redact(schema.raw(), v.raw(), detail::str(placeholder), alloc, &out);
  if (s != GUATIAO_OK) {
    guatiao_value_free(&out);
    return detail::error_of(s, "the value could not be redacted");
  }
  return value::adopt(out);
}

/// One secret and the destination that binds it. Both are paths, never a
/// value.
struct bound {
  /// The secret's path, `relays[0].key`.
  std::string key;
  /// The path of the destination that changed, `relays[0].url`; empty where
  /// nothing is stored for the placeholder.
  std::optional<std::string> by;

  friend bool operator==(const bound& a, const bound& b) { return a.key == b.key && a.by == b.by; }
  friend bool operator!=(const bound& a, const bound& b) { return !(a == b); }
};

/// One place a value holds a secret, or something nothing describes. A path
/// and a flag, never a value.
struct secret_place {
  /// The place's path, `relays[0].key`; empty for the whole value.
  std::string key;
  /// Whether the schema marks a secret there; false where nothing describes
  /// the value, which may be no secret at all.
  bool declared = false;

  friend bool operator==(const secret_place& a, const secret_place& b) {
    return a.key == b.key && a.declared == b.declared;
  }
  friend bool operator!=(const secret_place& a, const secret_place& b) { return !(a == b); }
};

namespace detail {

/// The `[{key, by}]` a refusal or a comparison wrote.
inline std::vector<bound> read_bounds(view list) {
  std::vector<bound> out;
  for (view entry : list.as_list()) {
    bound b{std::string(entry["key"].string_or("")), std::nullopt};
    if (auto by = entry["by"].string()) b.by = std::string(*by);
    out.push_back(std::move(b));
  }
  return out;
}

inline std::string refusal_message(const std::vector<bound>& refused) {
  std::string out = "these secrets have to be typed again: ";
  bool first = true;
  for (const bound& b : refused) {
    if (!first) out += ", ";
    first = false;
    out += "'" + b.key + "' " + (b.by ? "('" + *b.by + "' changed)" : std::string("(nothing is stored for it)"));
  }
  return out;
}

}  // namespace detail

/// The secrets `try_unredact` would not put back, when `e` is its refusal:
/// each one to type again, in the document's order. Empty for any other
/// error.
inline std::vector<bound> refused_secrets(const error& e) {
  return e.code() == status::bad_value ? detail::read_bounds(e.detail()) : std::vector<bound>();
}

/// `submitted` with the secrets a form left untouched put back from
/// `stored`, unless a destination that binds one changed.
///
/// A schema with no `x-destination` protects nothing: whoever may submit
/// the form sends the stored password to a host of their choosing. Mark
/// each host, port and address.
///
/// The write-back half of `try_redact`. Every secret position
/// (exactly those `try_redact` replaces, and what the schema does not
/// describe) holding `placeholder` takes the value at the same position in
/// `stored`; a secret holding anything else is kept as typed, and everything
/// else is kept as submitted. Positions pair by key and by the arm a variant
/// selects; a list's elements by the field their schema marks `x-identity`.
/// With no such field they pair by content: an element as redaction shows it,
/// so no secret counts, an undeclared key not counting, and a declared key
/// left out, null or empty, or holding its default being one and the same. A
/// content one element of each list has pairs them wherever they stand; one
/// several have pairs each with its own place, only when those places are the
/// same in both lists, not counting an added one that holds no placeholder;
/// then one element left over on each side, at one place,
/// pairs. Anything else pairs with nothing and is refused: two entries edited
/// in one call, or one moved and edited.
///
/// `bad_value` with a list as its detail (`refused_secrets` reads it) for
/// every placeholder that is refused: one bound by a field marked
/// `x-destination` that changed, appeared or was taken out, and one `stored`
/// has nothing for (a key it lacks, an element that pairs with nothing,
/// another arm). `bad_value` with no detail for a tree nested too deep.
inline result<value> try_unredact(view schema, view submitted, view stored, std::string_view placeholder,
                                  const guatiao_alloc* alloc = default_alloc()) {
  guatiao_value out = detail::blank();
  guatiao_value refused = detail::blank();
  guatiao_status s = guatiao_schema_unredact(schema.raw(), submitted.raw(), stored.raw(),
                                             detail::str(placeholder), alloc, &out, &refused);
  if (s == GUATIAO_OK) {
    guatiao_value_free(&refused);
    return value::adopt(out);
  }
  guatiao_value_free(&out);
  value list = value::adopt(refused);
  if (!list.is_list()) return detail::error_of(s, "the value could not be unredacted");
  std::string message = detail::refusal_message(detail::read_bounds(list));
  // The detail lives as long as the error: not in a caller's allocator that
  // may be gone by then.
  guatiao_value kept = list.release();
  if (detail::settle(kept, default_alloc()) != GUATIAO_OK) {
    guatiao_value_free(&kept);
    return ::guatiao::error(status::alloc, "the list of refused secrets could not be kept");
  }
  return ::guatiao::error(status::bad_value, std::move(message), kept);
}

/// Every secret of `submitted` that a changed destination binds, in the
/// document's order: what `try_unredact` refuses by, refusing nothing. For a
/// host that lets some people keep a secret on a change, restores secrets
/// its own way, or keeps them apart from the settings.
///
/// Listed are each secret a changed destination binds, typed new or left as
/// `placeholder`; each value marked `x-secret-name` one binds, and each such
/// name that changed itself (its `by` is then its own path); and each
/// `placeholder` nothing is stored for, with no `by`. An empty list means
/// `try_unredact` refuses nothing. Paths only, never a value.
inline result<std::vector<bound>> try_destinations_changed(view schema, view submitted, view stored,
                                                           std::string_view placeholder,
                                                           const guatiao_alloc* alloc = default_alloc()) {
  guatiao_value out = detail::blank();
  guatiao_status s = guatiao_schema_destinations_changed(schema.raw(), submitted.raw(), stored.raw(),
                                                         detail::str(placeholder), alloc, &out);
  value list = value::adopt(out);
  if (s != GUATIAO_OK) return detail::error_of(s, "the values could not be compared");
  return detail::read_bounds(list);
}

/// Where the secrets of `v` stand: every place `try_redact` replaces, in the
/// document's order. For a host that keeps secrets apart from its settings.
///
/// `key` is the path (`relays[0].key`), empty for the whole value;
/// `declared` is true where the schema marks a secret and false where
/// nothing describes the value (a key it does not declare, a value no arm
/// takes, a map or a list where a scalar is named), which the host may
/// decide by a rule of its own. A place is listed whatever it holds, a null
/// included; a secret that is a map or a list is one place. Paths and flags
/// only, never a value. Local `$ref`s are followed. `wrong_kind` for a
/// schema that is not a map, `bad_value` for a tree nested too deep.
inline result<std::vector<secret_place>> try_secret_places(view schema, view v,
                                                           const guatiao_alloc* alloc = default_alloc()) {
  guatiao_value out = detail::blank();
  guatiao_status s = guatiao_schema_secret_places(schema.raw(), v.raw(), alloc, &out);
  value list = value::adopt(out);
  if (s != GUATIAO_OK) return detail::error_of(s, "the secrets could not be placed");
  std::vector<secret_place> places;
  for (view entry : view(list).as_list())
    places.push_back(secret_place{std::string(entry["key"].string_or("")), entry["declared"].bool_or(false)});
  return places;
}

/// How two maps layer.
enum class merge_mode : std::uint32_t {
  /// Top-level keys replace; nested maps are not recursed into.
  simple = GUATIAO_MERGE_SIMPLE,
  /// Recursive maps, lists extended with unique items.
  deep = GUATIAO_MERGE_DEEP,
  /// Recursive maps, lists replaced whole. The usual choice.
  substitute = GUATIAO_MERGE_SUBSTITUTE,
};

/// What a merge also takes: whether `deep` merges the maps of two lists by
/// position, and per-path modes (`tls.ciphers`, `peers[0].name`).
struct merge_options {
  bool merge_lists = false;
  std::vector<std::pair<std::string, merge_mode>> overrides;
};

/// `later` layered over `earlier`, later winning: a new tree in `alloc`.
/// A disagreement is an error whose detail is the map describing it.
inline result<value> try_merge(merge_mode mode, view earlier, view later, const merge_options& options = {},
                               const guatiao_alloc* alloc = default_alloc()) {
  std::vector<guatiao_merge_override> overrides;
  overrides.reserve(options.overrides.size());
  for (const auto& o : options.overrides)
    overrides.push_back(guatiao_merge_override{detail::str(o.first), static_cast<std::uint32_t>(o.second)});
  guatiao_value out = detail::blank();
  guatiao_value err = detail::blank();
  guatiao_status s = guatiao_merge(static_cast<std::uint32_t>(mode), earlier.raw(), later.raw(), alloc,
                                   options.merge_lists ? GUATIAO_MERGE_OPT_MERGELISTS : 0u,
                                   overrides.empty() ? nullptr : overrides.data(), overrides.size(), &out, &err);
  if (s != GUATIAO_OK) {
    guatiao_value_free(&out);
    // The detail lives as long as the error: not in a caller's allocator
    // that may be gone by then.
    if (detail::settle(err, default_alloc()) != GUATIAO_OK) {
      guatiao_value_free(&err);
      err = detail::blank();
    }
    return detail::with_detail(s, err, "the two values do not merge");
  }
  guatiao_value_free(&err);
  return value::adopt(out);
}

#if GUATIAO_EXCEPTIONS
inline void validate(view schema, view config) { try_validate(schema, config).value(); }
inline value redact(view schema, view v, std::string_view placeholder, const guatiao_alloc* alloc = default_alloc()) {
  return try_redact(schema, v, placeholder, alloc).value();
}

/// What `unredact` throws for a refusal: an `error` of status `bad_value`
/// that holds each secret to type again, in the document's order.
class secrets_refused : public error {
 public:
  explicit secrets_refused(const error& e) : error(e), refused_(refused_secrets(e)) {}
  const std::vector<bound>& refused() const noexcept { return refused_; }

 private:
  std::vector<bound> refused_;
};

/// `try_unredact`, throwing `secrets_refused` for a refusal.
inline value unredact(view schema, view submitted, view stored, std::string_view placeholder,
                      const guatiao_alloc* alloc = default_alloc()) {
  auto back = try_unredact(schema, submitted, stored, placeholder, alloc);
  if (!back.ok() && back.error().detail().is_list()) throw secrets_refused(back.error());
  return std::move(back).value();
}
inline std::vector<bound> destinations_changed(view schema, view submitted, view stored, std::string_view placeholder,
                                               const guatiao_alloc* alloc = default_alloc()) {
  return try_destinations_changed(schema, submitted, stored, placeholder, alloc).value();
}
inline std::vector<secret_place> secret_places(view schema, view v, const guatiao_alloc* alloc = default_alloc()) {
  return try_secret_places(schema, v, alloc).value();
}
inline value merge(merge_mode mode, view earlier, view later, const merge_options& options = {},
                   const guatiao_alloc* alloc = default_alloc()) {
  return try_merge(mode, earlier, later, options, alloc).value();
}
#endif

}  // namespace GUATIAO_ABI
}  // namespace guatiao

#endif  // GUATIAO_SCHEMA_HPP
