// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// guatiao for C++: statuses, errors, results, allocators and values.
// Part of <guatiao/guatiao.hpp>; every type here is a thin owner or view
// over the structs of <guatiao.h>, and every operation calls its C
// function.

#ifndef GUATIAO_VALUE_HPP
#define GUATIAO_VALUE_HPP

#include <guatiao.h>

#include <atomic>
#include <charconv>
#include <clocale>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <initializer_list>
#include <iterator>
#include <limits>
#include <memory>
#include <new>
#include <optional>
#include <ostream>
#include <string>
#include <string_view>
#include <tuple>
#include <type_traits>
#include <utility>
#include <variant>
#include <vector>

#if !defined(_WIN32)
#include <stdlib.h>  // posix_memalign
#endif

#if defined(GUATIAO_NO_EXCEPTIONS)
#define GUATIAO_EXCEPTIONS 0
#elif defined(__cpp_exceptions) || defined(__EXCEPTIONS) || defined(_CPPUNWIND)
#define GUATIAO_EXCEPTIONS 1
#else
#define GUATIAO_EXCEPTIONS 0
#endif

// Code built with and without exceptions gets a set of names each, so a
// program mixing the two links each to its own: `result::value()` throws
// in one and aborts in the other, and one definition cannot serve both.
#if GUATIAO_EXCEPTIONS
#define GUATIAO_ABI cxx_exceptions
#else
#define GUATIAO_ABI cxx_no_exceptions
#endif

// Whether <charconv> converts floating point (libstdc++ 11, MSVC 2019,
// libc++ 20). Without it a double crosses through snprintf and strtod,
// with the locale's decimal point put back to '.';
// GUATIAO_CPP_NO_FLOAT_CHARCONV takes that path anyway (a test does).
#if !defined(GUATIAO_CPP_NO_FLOAT_CHARCONV) && defined(__cpp_lib_to_chars) && __cpp_lib_to_chars >= 201611L
#define GUATIAO_FLOAT_CHARCONV 1
#else
#define GUATIAO_FLOAT_CHARCONV 0
#endif

#define GUATIAO_CPP_VERSION "0.0.0-alpha.1"

namespace guatiao {
inline namespace GUATIAO_ABI {

// ---- statuses ---------------------------------------------------------

/// A `guatiao_status`: the codes <guatiao.h> names, and any other a
/// library answers.
enum class status : std::uint32_t {
  ok = GUATIAO_OK,
  bad_value = GUATIAO_ERR_BAD_VALUE,
  alloc = GUATIAO_ERR_ALLOC,
  wrong_kind = GUATIAO_ERR_WRONG_KIND,
  not_found = GUATIAO_ERR_NOT_FOUND,
  null = GUATIAO_ERR_NULL,
  gone = GUATIAO_ERR_GONE,
  unsupported = GUATIAO_ERR_UNSUPPORTED,
  busy = GUATIAO_ERR_BUSY,
  refused = GUATIAO_ERR_REFUSED,
  internal = GUATIAO_ERR_INTERNAL,
};

/// The constant's name without its prefix (`"bad value"`), or
/// `"status"` for a code <guatiao.h> does not name.
constexpr const char* status_name(status s) noexcept {
  switch (s) {
    case status::ok: return "ok";
    case status::bad_value: return "bad value";
    case status::alloc: return "allocation failed";
    case status::wrong_kind: return "wrong kind";
    case status::not_found: return "not found";
    case status::null: return "null argument";
    case status::gone: return "gone";
    case status::unsupported: return "unsupported";
    case status::busy: return "busy";
    case status::refused: return "refused by the host's check";
    case status::internal: return "internal";
  }
  return "status";
}

/// The kind of a stored value: `guatiao_value.tag`.
enum class tag : std::uint32_t {
  absent = GUATIAO_ABSENT,
  null = GUATIAO_NULL,
  boolean = GUATIAO_BOOL,
  number = GUATIAO_NUMBER,
  string = GUATIAO_STRING,
  bytes = GUATIAO_BYTES,
  list = GUATIAO_LIST,
  map = GUATIAO_MAP,
};

class view;
class value;
class node;
class map;
class list;

namespace detail {
template <class T>
constexpr bool is_char_v = std::is_same_v<T, char> || std::is_same_v<T, wchar_t> || std::is_same_v<T, char16_t> ||
                           std::is_same_v<T, char32_t>
#if defined(__cpp_char8_t)
                           || std::is_same_v<T, char8_t>
#endif
    ;
/// An integer that is a number, not a character or a truth value.
template <class I>
constexpr bool is_number_v = std::is_integral_v<I> && !std::is_same_v<I, bool> && !is_char_v<I>;
template <class I>
using if_index = std::enable_if_t<is_number_v<I>, int>;

/// The types that own a tree: a view taken from a temporary one dangles.
template <class T>
struct owns : std::false_type {};
template <>
struct owns<value> : std::true_type {};
template <>
struct owns<map> : std::true_type {};
template <>
struct owns<list> : std::true_type {};
}  // namespace detail

// ---- errors -------------------------------------------------------------

/// A failed call: its status, the other side's words (empty when it gave
/// none), and, for the calls that say more, a map of detail (see each
/// call). Thrown by the throwing forms; carried by a `result`.
class error : public std::exception {
 public:
  error() noexcept = default;
  explicit error(status code, std::string message = {}) : code_(code), message_(std::move(message)) {}
  /// Takes `detail`, a tree the call built, as this error's detail.
  error(status code, std::string message, guatiao_value detail);

  status code() const noexcept { return code_; }
  const std::string& message() const noexcept { return message_; }
  /// The detail map, or an absent view.
  view detail() const noexcept;
  const char* what() const noexcept override {
    return message_.empty() ? status_name(code_) : message_.c_str();
  }

 private:
  status code_ = status::internal;
  std::string message_;
  std::shared_ptr<guatiao_value> detail_;
};

namespace detail {

/// Throws `e`, or prints it and aborts where exceptions are off.
[[noreturn]] inline void fail(const error& e) {
#if GUATIAO_EXCEPTIONS
  throw e;
#else
  std::fprintf(stderr, "guatiao: %s\n", e.what());
  std::abort();
#endif
}

}  // namespace detail

/// What a `try_` call answers: its value, or the `error` it failed with.
/// `value()` throws that error (aborts where exceptions are off).
template <class T>
class [[nodiscard]] result {
  static_assert(!std::is_reference_v<T>, "a result holds a value, not a reference");

 public:
  result(T v) : v_(std::in_place_index<0>, std::move(v)) {}
  result(::guatiao::error e) : v_(std::in_place_index<1>, std::move(e)) {}

  bool ok() const noexcept { return v_.index() == 0; }
  explicit operator bool() const noexcept { return ok(); }
  /// `status::ok`, or the error's status.
  status code() const noexcept { return ok() ? status::ok : std::get_if<1>(&v_)->code(); }
  /// The error; only after `!ok()`.
  const ::guatiao::error& error() const noexcept { return *std::get_if<1>(&v_); }

  T& value() & {
    if (!ok()) detail::fail(error());
    return *std::get_if<0>(&v_);
  }
  const T& value() const& {
    if (!ok()) detail::fail(error());
    return *std::get_if<0>(&v_);
  }
  T&& value() && {
    if (!ok()) detail::fail(error());
    return std::move(*std::get_if<0>(&v_));
  }
  T value_or(T fallback) && { return ok() ? std::move(*std::get_if<0>(&v_)) : std::move(fallback); }

  /// Unchecked: only after `ok()`.
  T& operator*() & noexcept { return *std::get_if<0>(&v_); }
  const T& operator*() const& noexcept { return *std::get_if<0>(&v_); }
  T&& operator*() && noexcept { return std::move(*std::get_if<0>(&v_)); }
  T* operator->() noexcept { return std::get_if<0>(&v_); }
  const T* operator->() const noexcept { return std::get_if<0>(&v_); }

 private:
  std::variant<T, ::guatiao::error> v_;
};

/// A call that answers nothing but whether it happened.
template <>
class [[nodiscard]] result<void> {
 public:
  result() noexcept = default;
  result(::guatiao::error e) : e_(std::move(e)) {}

  bool ok() const noexcept { return !e_.has_value(); }
  explicit operator bool() const noexcept { return ok(); }
  status code() const noexcept { return ok() ? status::ok : e_->code(); }
  const ::guatiao::error& error() const noexcept { return *e_; }
  void value() const {
    if (!ok()) detail::fail(*e_);
  }

 private:
  std::optional<::guatiao::error> e_;
};

namespace detail {

inline ::guatiao::error error_of(guatiao_status s, std::string message = {}) {
  return ::guatiao::error(static_cast<status>(s), std::move(message));
}

inline result<void> check(guatiao_status s) {
  if (s == GUATIAO_OK) return {};
  return error_of(s);
}

/// Overwrites `n` bytes with zeros by writes the optimiser cannot drop.
inline void scrub(void* p, std::size_t n) noexcept {
  volatile unsigned char* q = static_cast<volatile unsigned char*>(p);
  for (std::size_t i = 0; i < n; ++i) q[i] = 0;
  std::atomic_signal_fence(std::memory_order_seq_cst);
}

/// Zeroes a string's whole buffer, its capacity and not only its length
/// (a shrunk or moved-from string keeps its old bytes there), and empties it.
inline void wipe_string(std::string& s) noexcept {
  s.resize(s.capacity());  // never reallocates: the length reaches the capacity
  scrub(&s[0], s.size());
  s.clear();
}

/// As `wipe_string`, for a vector of bytes.
inline void wipe_bytes(std::vector<std::uint8_t>& b) noexcept {
  b.resize(b.capacity());
  scrub(b.data(), b.size());
  b.clear();
}

/// How many `reveal` callbacks run on this thread. While one does, a call
/// that would free or move a buffer the callback may be reading is refused
/// with `status::busy`.
inline int& reveal_depth() noexcept {
  static thread_local int depth = 0;
  return depth;
}
inline bool revealing() noexcept { return reveal_depth() > 0; }

struct reveal_scope {
  reveal_scope() noexcept { ++reveal_depth(); }
  ~reveal_scope() { --reveal_depth(); }
  reveal_scope(const reveal_scope&) = delete;
  reveal_scope& operator=(const reveal_scope&) = delete;
};

/// The refusal of a write while a callback reads: no words, so building it
/// allocates nothing.
template <class R>
constexpr bool nothrow_answer_v = std::is_void_v<R> || std::is_nothrow_move_constructible_v<R>;

inline ::guatiao::error revealed_now() noexcept { return ::guatiao::error(status::busy); }

}  // namespace detail

// ---- allocators ----------------------------------------------------------

namespace detail {

constexpr std::size_t plain_align = alignof(std::max_align_t);

inline void* system_alloc_fn(void*, std::size_t size, std::size_t align) {
  if (size == 0) return nullptr;
  if (align <= plain_align) return std::malloc(size);
#if defined(_WIN32)
  return _aligned_malloc(size, align);
#else
  void* p = nullptr;
  return posix_memalign(&p, align < sizeof(void*) ? sizeof(void*) : align, size) == 0 ? p : nullptr;
#endif
}

inline void system_free_fn(void*, void* p, std::size_t, std::size_t align) {
  if (!p) return;
#if defined(_WIN32)
  if (align > plain_align) {
    _aligned_free(p);
    return;
  }
#else
  (void)align;
#endif
  std::free(p);
}

}  // namespace detail

/// An allocator over the C library's heap: one per binary that includes
/// this header, alive for the process.
inline const guatiao_alloc* system_alloc() noexcept {
  static const guatiao_alloc a = {
      static_cast<std::uint32_t>(sizeof(guatiao_alloc)), nullptr, &detail::system_alloc_fn,
      &detail::system_free_fn, nullptr, 0};
  return &a;
}

/// The library's wiping allocator: every block freed through it (when a
/// tree is freed, grows, or moves elsewhere) is overwritten with zeros
/// first. One per binary that includes this header, alive for the process.
inline const guatiao_alloc* wiping_alloc() noexcept {
  static const guatiao_alloc a = []() noexcept {
    guatiao_alloc out{};
    (void)guatiao_alloc_wiping(&out);
    return out;
  }();
  return &a;
}

/// The allocator a call builds in when it is not given one, and the one
/// this binding's own scratch trees use: `system_alloc()`, unless the
/// translation unit defines `GUATIAO_CPP_DEFAULT_ALLOC` as the name of a
/// function answering another before including this header (what a test
/// counting every block does; define it the same way in every file of a
/// program, or not at all).
inline const guatiao_alloc* default_alloc() noexcept {
#if defined(GUATIAO_CPP_DEFAULT_ALLOC)
  return GUATIAO_CPP_DEFAULT_ALLOC();
#else
  return system_alloc();
#endif
}

// ---- bytes --------------------------------------------------------------

/// Borrowed bytes: what a BYTES value holds, and what a call reads.
class bytes_view {
 public:
  constexpr bytes_view() noexcept = default;
  constexpr bytes_view(const std::uint8_t* data, std::size_t size) noexcept : data_(data), size_(size) {}
  bytes_view(const std::vector<std::uint8_t>& v) noexcept : data_(v.data()), size_(v.size()) {}
  /// The bytes of a text, as they are.
  static bytes_view of(std::string_view s) noexcept {
    return {reinterpret_cast<const std::uint8_t*>(s.data()), s.size()};
  }

  constexpr const std::uint8_t* data() const noexcept { return data_; }
  constexpr std::size_t size() const noexcept { return size_; }
  constexpr bool empty() const noexcept { return size_ == 0; }
  constexpr const std::uint8_t* begin() const noexcept { return data_; }
  constexpr const std::uint8_t* end() const noexcept { return data_ + size_; }
  constexpr std::uint8_t operator[](std::size_t i) const noexcept { return data_[i]; }
  std::vector<std::uint8_t> to_vector() const { return {begin(), end()}; }
  friend bool operator==(bytes_view a, bytes_view b) noexcept {
    return a.size_ == b.size_ && (a.size_ == 0 || std::memcmp(a.data_, b.data_, a.size_) == 0);
  }
  friend bool operator!=(bytes_view a, bytes_view b) noexcept { return !(a == b); }

  guatiao_bytes raw() const noexcept { return guatiao_bytes{size_ ? data_ : nullptr, size_}; }

 private:
  const std::uint8_t* data_ = nullptr;
  std::size_t size_ = 0;
};

/// Borrowed writable bytes: the caller's memory, written in place for one
/// call (an object kind's `&mut [u8]`).
class bytes_mut {
 public:
  constexpr bytes_mut() noexcept = default;
  constexpr bytes_mut(std::uint8_t* data, std::size_t size) noexcept : data_(data), size_(size) {}
  bytes_mut(std::vector<std::uint8_t>& v) noexcept : data_(v.data()), size_(v.size()) {}
  template <std::size_t N>
  constexpr bytes_mut(std::uint8_t (&a)[N]) noexcept : data_(a), size_(N) {}

  constexpr std::uint8_t* data() const noexcept { return data_; }
  constexpr std::size_t size() const noexcept { return size_; }
  constexpr std::uint8_t* begin() const noexcept { return data_; }
  constexpr std::uint8_t* end() const noexcept { return data_ + size_; }
  constexpr std::uint8_t& operator[](std::size_t i) const noexcept { return data_[i]; }

  guatiao_bytes_mut raw() const noexcept { return guatiao_bytes_mut{size_ ? data_ : nullptr, size_}; }

 private:
  std::uint8_t* data_ = nullptr;
  std::size_t size_ = 0;
};

namespace detail {

inline guatiao_str str(std::string_view s) noexcept {
  guatiao_str out;
  out.ptr = reinterpret_cast<const std::uint8_t*>(s.data());
  out.len = s.size();
  return out;
}

inline std::string_view text(guatiao_str s) noexcept {
  return s.len ? std::string_view(reinterpret_cast<const char*>(s.ptr), s.len) : std::string_view();
}

inline std::string_view text(const guatiao_string& s) noexcept {
  return s.len ? std::string_view(reinterpret_cast<const char*>(s.ptr), s.len) : std::string_view();
}

/// Whether `s` is UTF-8: what every text crossing into guatiao must be.
inline bool is_utf8(std::string_view s) noexcept {
  const auto* p = reinterpret_cast<const unsigned char*>(s.data());
  std::size_t n = s.size(), i = 0;
  while (i < n) {
    unsigned c = p[i];
    if (c < 0x80) {
      ++i;
      continue;
    }
    std::size_t len;
    unsigned min;
    if ((c & 0xE0) == 0xC0) {
      len = 2, min = 0x80, c &= 0x1F;
    } else if ((c & 0xF0) == 0xE0) {
      len = 3, min = 0x800, c &= 0x0F;
    } else if ((c & 0xF8) == 0xF0) {
      len = 4, min = 0x10000, c &= 0x07;
    } else {
      return false;
    }
    if (n - i < len) return false;
    for (std::size_t k = 1; k < len; ++k) {
      unsigned d = p[i + k];
      if ((d & 0xC0) != 0x80) return false;
      c = (c << 6) | (d & 0x3F);
    }
    if (c < min || c > 0x10FFFF || (c >= 0xD800 && c <= 0xDFFF)) return false;
    i += len;
  }
  return true;
}

/// A guatiao_string's bytes released through the allocator it records.
inline void release_string(guatiao_string& s) noexcept {
  if (s.cap && s.alloc && s.alloc->free) s.alloc->free(s.alloc->ctx, s.ptr, s.cap, 1);
  s = guatiao_string{};
}

/// An owned copy of `text` in `a`, as a guatiao_string; false when `a`
/// refuses.
inline bool make_string(const guatiao_alloc* a, std::string_view text, guatiao_string& out) noexcept {
  out = guatiao_string{};
  if (text.empty()) return true;
  if (!a || !a->alloc) return false;
  void* p = a->alloc(a->ctx, text.size(), 1);
  if (!p) return false;
  std::memcpy(p, text.data(), text.size());
  out.ptr = static_cast<std::uint8_t*>(p);
  out.len = out.cap = text.size();
  out.alloc = a;
  return true;
}

inline guatiao_value blank() noexcept {
  guatiao_value v;
  std::memset(&v, 0, sizeof v);
  return v;
}

/// The allocator a container node records: its own buffer's, or null.
inline const guatiao_alloc* recorded(const guatiao_value& v) noexcept {
  switch (v.tag) {
    case GUATIAO_STRING: return v.payload.text.alloc;
    case GUATIAO_NUMBER: return v.payload.number.alloc;
    case GUATIAO_BYTES: return v.payload.bytes.alloc;
    case GUATIAO_LIST: return v.payload.list.alloc;
    case GUATIAO_MAP: return v.payload.map.alloc;
    default: return nullptr;
  }
}

/// A number's exact text read as an integer of type `I`, refusing a
/// fraction, an exponent, and anything out of range: never truncated.
template <class I>
std::optional<I> integer_of(std::string_view t) noexcept {
  if (t.empty()) return std::nullopt;
  for (char c : t)
    if (c == '.' || c == 'e' || c == 'E') return std::nullopt;
  I out{};
  auto r = std::from_chars(t.data(), t.data() + t.size(), out);
  if (r.ec != std::errc() || r.ptr != t.data() + t.size()) return std::nullopt;
  return out;
}

#if !GUATIAO_FLOAT_CHARCONV
/// The decimal point the C library's locale writes and reads: what
/// `snprintf` and `strtod` use where `<charconv>` has no floating point.
inline char locale_point() noexcept {
  const lconv* l = std::localeconv();
  return (l && l->decimal_point && l->decimal_point[0]) ? l->decimal_point[0] : '.';
}
#endif

inline std::optional<double> double_of(std::string_view t) noexcept {
  if (t.empty()) return std::nullopt;
#if GUATIAO_FLOAT_CHARCONV
  double out = 0;
  auto r = std::from_chars(t.data(), t.data() + t.size(), out);
  if (r.ec != std::errc() || r.ptr != t.data() + t.size()) return std::nullopt;
  return out;
#else
  char buf[344];
  if (t.size() >= sizeof buf) return std::nullopt;
  char point = locale_point();
  for (std::size_t i = 0; i < t.size(); ++i) buf[i] = t[i] == '.' ? point : t[i];
  buf[t.size()] = '\0';
  char* end = nullptr;
  double out = std::strtod(buf, &end);
  if (end != buf + t.size()) return std::nullopt;
  return out;
#endif
}

/// The shortest text that reads back as `d`; empty for a NaN or an
/// infinity, which no number spells.
inline std::string text_of(double d) {
  if (d != d || d > std::numeric_limits<double>::max() || d < -std::numeric_limits<double>::max())
    return {};
  char buf[64];
#if GUATIAO_FLOAT_CHARCONV
  auto r = std::to_chars(buf, buf + sizeof buf, d);
  return std::string(buf, r.ptr);
#else
  // The fewest significant digits that read back as `d`, as to_chars
  // writes, with the locale's decimal point put back to '.'.
  char point = locale_point();
  for (int digits = 1; digits <= 17; ++digits) {
    std::snprintf(buf, sizeof buf, "%.*g", digits, d);
    if (digits == 17 || std::strtod(buf, nullptr) == d) break;
  }
  std::string s(buf);
  for (char& c : s)
    if (c == point) c = '.';
  return s;
#endif
}

template <class I>
std::string text_of_integer(I i) {
  char buf[32];
  auto r = std::to_chars(buf, buf + sizeof buf, i);
  return std::string(buf, r.ptr);
}

}  // namespace detail

// ---- reading ------------------------------------------------------------

class map_view;
class list_view;

/// A read-only span over a string's, number's or bytes' own memory, with
/// no copy made, handed to the callback of `reveal`. It is neither
/// copyable nor movable and only the binding makes one, so it cannot leave
/// the callback; while the callback runs, the binding refuses to wipe,
/// change or hand over a tree. Destroying the owner (or moving another
/// value over it) from inside the callback is undefined, as for any
/// `std::string_view`; so is keeping the pointers `data()` and
/// `string_view()` answer past the callback.
class revealed {
 public:
  revealed(const revealed&) = delete;
  revealed& operator=(const revealed&) = delete;

  constexpr const std::uint8_t* data() const noexcept { return data_; }
  constexpr std::size_t size() const noexcept { return size_; }
  constexpr bool empty() const noexcept { return size_ == 0; }
  constexpr const std::uint8_t* begin() const noexcept { return data_; }
  constexpr const std::uint8_t* end() const noexcept { return data_ + size_; }
  constexpr std::uint8_t operator[](std::size_t i) const noexcept { return data_[i]; }
  constexpr bytes_view bytes() const noexcept { return bytes_view(data_, size_); }
  std::string_view string_view() const noexcept {
    return size_ ? std::string_view(reinterpret_cast<const char*>(data_), size_) : std::string_view();
  }
  /// Compares every byte of the longer span, whatever the first difference,
  /// so the time taken does not say where two secrets differ.
  friend bool operator==(const revealed& a, const revealed& b) noexcept {
    const std::size_t n = a.size_ > b.size_ ? a.size_ : b.size_;
    volatile unsigned diff = static_cast<unsigned>(a.size_ != b.size_);
    for (std::size_t i = 0; i < n; ++i) {
      unsigned x = i < a.size_ ? a.data_[i] : 0u;
      unsigned y = i < b.size_ ? b.data_[i] : 0u;
      diff = diff | (x ^ y);
    }
    return diff == 0;
  }
  friend bool operator!=(const revealed& a, const revealed& b) noexcept { return !(a == b); }

 private:
  template <class D>
  friend class reader;
  constexpr revealed(const std::uint8_t* data, std::size_t size) noexcept
      : data_(size ? data : nullptr), size_(size) {}
  const std::uint8_t* data_ = nullptr;
  std::size_t size_ = 0;
};

/// The read operations every value handle shares, over the node
/// `Derived::address()` answers (null reads as absent).
template <class Derived>
class reader {
 public:
  ::guatiao::tag tag() const noexcept {
    const guatiao_value* n = self();
    return n ? static_cast<::guatiao::tag>(n->tag) : ::guatiao::tag::absent;
  }
  bool is_absent() const noexcept { return tag() == ::guatiao::tag::absent; }
  bool is_null() const noexcept { return tag() == ::guatiao::tag::null; }
  bool is_bool() const noexcept { return tag() == ::guatiao::tag::boolean; }
  bool is_number() const noexcept { return tag() == ::guatiao::tag::number; }
  bool is_string() const noexcept { return tag() == ::guatiao::tag::string; }
  bool is_bytes() const noexcept { return tag() == ::guatiao::tag::bytes; }
  bool is_list() const noexcept { return tag() == ::guatiao::tag::list; }
  bool is_map() const noexcept { return tag() == ::guatiao::tag::map; }
  /// Whether any buffer of this node's tree lives in the wiping allocator:
  /// a text, a number, bytes, a map key, or a list's or map's own array.
  bool is_sensitive() const noexcept { return guatiao_value_is_sensitive(self()); }

  /// The boolean, or nothing for another kind.
  std::optional<bool> boolean() const noexcept {
    if (!is_bool()) return std::nullopt;
    return self()->payload.b;
  }
  /// A STRING's text, or nothing for another kind (a NUMBER included). An
  /// unscoped view: it dangles as soon as the tree is changed or freed. To
  /// read a secret, use `reveal`.
  std::optional<std::string_view> string() const noexcept {
    if (!is_string()) return std::nullopt;
    return detail::text(self()->payload.text);
  }
  /// A NUMBER's exact text, or nothing for another kind.
  std::optional<std::string_view> number_text() const noexcept {
    if (!is_number()) return std::nullopt;
    return detail::text(self()->payload.number);
  }
  /// A BYTES value's bytes, or nothing for another kind.
  std::optional<bytes_view> bytes() const noexcept {
    if (!is_bytes()) return std::nullopt;
    const guatiao_buffer& b = self()->payload.bytes;
    return bytes_view(b.len ? b.ptr : nullptr, b.len);
  }

  /// This value as `T`, or nothing when it is another kind or does not
  /// fit: `bool`, every integer type (from a number's text, exactly:
  /// never truncated or rounded), `float` and `double` (the nearest),
  /// `std::string_view` and `std::string` (a STRING), `bytes_view`.
  template <class T>
  std::optional<T> as() const {
    if constexpr (std::is_same_v<T, bool>) {
      return boolean();
    } else if constexpr (detail::is_number_v<T>) {
      auto t = number_text();
      if (!t) return std::nullopt;
      return detail::integer_of<T>(*t);
    } else if constexpr (std::is_floating_point_v<T>) {
      auto t = number_text();
      if (!t) return std::nullopt;
      auto d = detail::double_of(*t);
      if (!d) return std::nullopt;
      return static_cast<T>(*d);
    } else if constexpr (std::is_same_v<T, std::string_view>) {
      return string();
    } else if constexpr (std::is_same_v<T, std::string>) {
      auto s = string();
      if (!s) return std::nullopt;
      return std::string(*s);
    } else if constexpr (std::is_same_v<T, bytes_view>) {
      return bytes();
    } else {
      static_assert(sizeof(T) == 0,
                    "guatiao: as<T> reads bool, integers (not characters), floating point, text and bytes");
    }
  }

  bool bool_or(bool fallback) const noexcept { return boolean().value_or(fallback); }
  std::int64_t int_or(std::int64_t fallback) const noexcept {
    return as<std::int64_t>().value_or(fallback);
  }
  double float_or(double fallback) const { return as<double>().value_or(fallback); }
  std::string_view string_or(std::string_view fallback) const noexcept {
    return string().value_or(fallback);
  }

  /// The map this value is; an empty view for another kind (`is_map()`
  /// tells the two apart). It borrows: `for (auto e : v.as_map())` reads
  /// `v` while `v` lives, so asking it of a temporary owner is refused at
  /// compile time.
  map_view as_map() const& noexcept;
  map_view as_map() const&& noexcept;
  /// The list this value is; an empty view for another kind. As `as_map`.
  list_view as_list() const& noexcept;
  list_view as_list() const&& noexcept;

  /// The value under `key` in a map; absent when there is none, or this is
  /// not a map. Keys compare as bytes.
  view find(std::string_view key) const noexcept;
  bool contains(std::string_view key) const noexcept;
  /// The element at `index` of a list; absent past the end, or when this
  /// is not a list.
  view at(std::size_t index) const noexcept;
  view operator[](std::string_view key) const noexcept;
  view operator[](const char* key) const noexcept;
  template <class I, detail::if_index<I> = 0>
  view operator[](I index) const noexcept;
  /// How many entries a map holds, or elements a list; 0 for anything
  /// else.
  std::size_t size() const noexcept {
    const guatiao_value* n = self();
    if (!n) return 0;
    if (n->tag == GUATIAO_MAP) return n->payload.map.len;
    if (n->tag == GUATIAO_LIST) return n->payload.list.len;
    return 0;
  }

  /// A deep copy, built in `alloc`.
  result<value> try_clone(const guatiao_alloc* alloc = default_alloc()) const;
#if GUATIAO_EXCEPTIONS
  value clone(const guatiao_alloc* alloc = default_alloc()) const;
#endif

  /// Calls `f` with a `revealed` span over this string's, number's or bytes'
  /// own memory, with no copy made, and answers what `f` answers (WRONG_KIND
  /// for any other kind, and `f` is not called). While `f` runs, this
  /// thread's `wipe`, writes, `assign` and handing a tree to a slot answer
  /// `status::busy`. `f` answers nothing that points into the span (no
  /// reference, pointer, `string_view` or `bytes_view`). Nothing in this
  /// call allocates or throws: it is `noexcept` when `f` is.
  template <class F>
  auto try_reveal(F&& f) const noexcept(std::is_nothrow_invocable_v<F&, const revealed&> &&
                                         detail::nothrow_answer_v<std::invoke_result_t<F&, const revealed&>>)
      -> result<std::invoke_result_t<F&, const revealed&>> {
    using R = std::invoke_result_t<F&, const revealed&>;
    static_assert(!std::is_reference_v<R> && !std::is_pointer_v<R> && !std::is_same_v<R, std::string_view> &&
                      !std::is_same_v<R, bytes_view> && !std::is_same_v<R, std::optional<std::string_view>>,
                  "guatiao: the callback of reveal answers nothing that points into the span: copy what it needs out");
    const guatiao_value* n = self();
    const guatiao_string* text = nullptr;
    const guatiao_buffer* buf = nullptr;
    if (n) {
      if (n->tag == GUATIAO_STRING) text = &n->payload.text;
      else if (n->tag == GUATIAO_NUMBER) text = &n->payload.number;
      else if (n->tag == GUATIAO_BYTES) buf = &n->payload.bytes;
    }
    if (!text && !buf) return detail::error_of(GUATIAO_ERR_WRONG_KIND);
    detail::reveal_scope scope;
    const revealed span = text ? revealed(text->ptr, text->len) : revealed(buf->ptr, buf->len);
    if constexpr (std::is_void_v<R>) {
      f(span);
      return {};
    } else {
      return f(span);
    }
  }
#if GUATIAO_EXCEPTIONS
  /// As `try_reveal`, throwing the error.
  template <class F>
  auto reveal(F&& f) const -> std::invoke_result_t<F&, const revealed&> {
    return try_reveal(std::forward<F>(f)).value();
  }
#endif

 private:
  const guatiao_value* self() const noexcept { return static_cast<const Derived*>(this)->address(); }
};

/// A borrowed, read-only node: valid while what it points into is, and
/// until a write moves the array it sits in. A null pointer is ABSENT.
class view : public reader<view> {
 public:
  constexpr view() noexcept = default;
  constexpr explicit view(const guatiao_value* node) noexcept : node_(node) {}
  /// The node's address, or null for an absent view over nothing.
  constexpr const guatiao_value* address() const noexcept { return node_; }
  constexpr const guatiao_value* raw() const noexcept { return node_; }

 private:
  const guatiao_value* node_ = nullptr;
};

/// A kind's borrowed value that may be no value at all (`nullable` in its
/// description, `Option<&Value>` in Rust): empty, it crosses as a null
/// pointer. A `view` given as a slot's plain `view` argument is always a
/// node: an empty one crosses as a null value.
class nullable_view {
 public:
  constexpr nullable_view() noexcept = default;
  constexpr nullable_view(std::nullptr_t) noexcept {}
  constexpr nullable_view(view v) noexcept : node_(v.raw()) {}
  /// What converts to a view (a `value`, a `map`, ...), borrowed as one.
  template <class T, std::enable_if_t<!std::is_same_v<std::decay_t<T>, view> &&
                                          !std::is_same_v<std::decay_t<T>, nullable_view> &&
                                          std::is_convertible_v<const T&, view>,
                                      int> = 0>
  nullable_view(const T& t) noexcept : node_(static_cast<view>(t).raw()) {}
  /// Whether a value was given.
  constexpr bool has_value() const noexcept { return node_ != nullptr; }
  constexpr explicit operator bool() const noexcept { return has_value(); }
  /// The value given; an absent view when none was.
  constexpr view operator*() const noexcept { return view(node_); }
  constexpr const guatiao_value* raw() const noexcept { return node_; }

 private:
  const guatiao_value* node_ = nullptr;
};

/// Deep equality: the same kind, the same text, bytes and booleans, maps
/// holding the same pairs IN THE SAME ORDER. Numbers compare as text.
bool operator==(view a, view b);
inline bool operator!=(view a, view b) { return !(a == b); }

/// Writes `v`'s display text (`guatiao_value_display`): `[sensitive]` for
/// any node or map key in the wiping allocator.
inline std::ostream& operator<<(std::ostream& os, view v) {
  const guatiao_value abs = detail::blank();
  const guatiao_value* raw = v.raw() ? v.raw() : &abs;
  guatiao_value out = detail::blank();
  if (guatiao_value_display(raw, default_alloc(), &out) != GUATIAO_OK) {
    guatiao_value_free(&out);
    os.setstate(std::ios_base::failbit);
    return os;
  }
  if (out.tag == GUATIAO_STRING && out.payload.text.len) {
    os.write(reinterpret_cast<const char*>(out.payload.text.ptr),
             static_cast<std::streamsize>(out.payload.text.len));
  }
  guatiao_value_free(&out);
  return os;
}

namespace detail {
/// What `->` on an iterator answering a proxy points at: the proxy.
template <class T>
struct arrow {
  T held;
  const T* operator->() const noexcept { return &held; }
};
}  // namespace detail

/// One map entry, read-only.
struct entry {
  std::string_view key;
  view value;
};

/// A borrowed map: a `const guatiao_map *`, entries in insertion order.
class map_view {
 public:
  class iterator {
   public:
    // A proxy answers each element, which the legacy categories allow only
    // of an input iterator; C++20 ranges see it as random access.
    using iterator_category = std::input_iterator_tag;
#if defined(__cpp_lib_ranges)
    using iterator_concept = std::random_access_iterator_tag;
#endif
    using value_type = entry;
    using difference_type = std::ptrdiff_t;
    using pointer = void;
    using reference = entry;
    iterator() noexcept = default;
    explicit iterator(const guatiao_entry* p) noexcept : p_(p) {}
    entry operator*() const noexcept { return entry{detail::text(p_->key), view(&p_->value)}; }
    detail::arrow<entry> operator->() const noexcept { return {**this}; }
    iterator& operator++() noexcept { return ++p_, *this; }
    iterator operator++(int) noexcept { return iterator(p_++); }
    iterator& operator--() noexcept { return --p_, *this; }
    iterator& operator+=(difference_type d) noexcept { return p_ += d, *this; }
    friend iterator operator+(iterator i, difference_type d) noexcept { return i += d; }
    friend difference_type operator-(iterator a, iterator b) noexcept { return a.p_ - b.p_; }
    entry operator[](difference_type d) const noexcept { return *(*this + d); }
    iterator operator--(int) noexcept { return iterator(p_--); }
    iterator& operator-=(difference_type d) noexcept { return p_ -= d, *this; }
    friend iterator operator+(difference_type d, iterator i) noexcept { return i += d; }
    friend iterator operator-(iterator i, difference_type d) noexcept { return i -= d; }
    friend bool operator==(iterator a, iterator b) noexcept { return a.p_ == b.p_; }
    friend bool operator!=(iterator a, iterator b) noexcept { return a.p_ != b.p_; }
    friend bool operator<(iterator a, iterator b) noexcept { return a.p_ < b.p_; }
    friend bool operator>(iterator a, iterator b) noexcept { return a.p_ > b.p_; }
    friend bool operator<=(iterator a, iterator b) noexcept { return a.p_ <= b.p_; }
    friend bool operator>=(iterator a, iterator b) noexcept { return a.p_ >= b.p_; }

   private:
    const guatiao_entry* p_ = nullptr;
  };

  constexpr map_view() noexcept = default;
  constexpr explicit map_view(const guatiao_map* m) noexcept : m_(m) {}
  const guatiao_map* raw() const noexcept { return m_; }

  std::size_t size() const noexcept { return m_ ? m_->len : 0; }
  bool empty() const noexcept { return size() == 0; }
  iterator begin() const noexcept { return iterator(size() ? m_->ptr : nullptr); }
  iterator end() const noexcept { return iterator(size() ? m_->ptr + m_->len : nullptr); }
  /// The value under `key`, absent when there is none.
  view find(std::string_view key) const noexcept {
    for (std::size_t i = 0; i < size(); ++i)
      if (detail::text(m_->ptr[i].key) == key) return view(&m_->ptr[i].value);
    return view();
  }
  bool contains(std::string_view key) const noexcept { return !find(key).is_absent(); }
  view operator[](std::string_view key) const noexcept { return find(key); }
  /// The keys, in order.
  std::vector<std::string_view> keys() const {
    std::vector<std::string_view> out;
    out.reserve(size());
    for (entry e : *this) out.push_back(e.key);
    return out;
  }

 private:
  const guatiao_map* m_ = nullptr;
};

/// A borrowed list: a `const guatiao_list *`.
class list_view {
 public:
  class iterator {
   public:
    // A proxy answers each element, which the legacy categories allow only
    // of an input iterator; C++20 ranges see it as random access.
    using iterator_category = std::input_iterator_tag;
#if defined(__cpp_lib_ranges)
    using iterator_concept = std::random_access_iterator_tag;
#endif
    using value_type = view;
    using difference_type = std::ptrdiff_t;
    using pointer = void;
    using reference = view;
    iterator() noexcept = default;
    explicit iterator(const guatiao_value* p) noexcept : p_(p) {}
    view operator*() const noexcept { return view(p_); }
    detail::arrow<view> operator->() const noexcept { return {view(p_)}; }
    iterator& operator++() noexcept { return ++p_, *this; }
    iterator operator++(int) noexcept { return iterator(p_++); }
    iterator& operator--() noexcept { return --p_, *this; }
    iterator& operator+=(difference_type d) noexcept { return p_ += d, *this; }
    friend iterator operator+(iterator i, difference_type d) noexcept { return i += d; }
    friend difference_type operator-(iterator a, iterator b) noexcept { return a.p_ - b.p_; }
    view operator[](difference_type d) const noexcept { return view(p_ + d); }
    iterator operator--(int) noexcept { return iterator(p_--); }
    iterator& operator-=(difference_type d) noexcept { return p_ -= d, *this; }
    friend iterator operator+(difference_type d, iterator i) noexcept { return i += d; }
    friend iterator operator-(iterator i, difference_type d) noexcept { return i -= d; }
    friend bool operator==(iterator a, iterator b) noexcept { return a.p_ == b.p_; }
    friend bool operator!=(iterator a, iterator b) noexcept { return a.p_ != b.p_; }
    friend bool operator<(iterator a, iterator b) noexcept { return a.p_ < b.p_; }
    friend bool operator>(iterator a, iterator b) noexcept { return a.p_ > b.p_; }
    friend bool operator<=(iterator a, iterator b) noexcept { return a.p_ <= b.p_; }
    friend bool operator>=(iterator a, iterator b) noexcept { return a.p_ >= b.p_; }

   private:
    const guatiao_value* p_ = nullptr;
  };

  constexpr list_view() noexcept = default;
  constexpr explicit list_view(const guatiao_list* l) noexcept : l_(l) {}
  const guatiao_list* raw() const noexcept { return l_; }

  std::size_t size() const noexcept { return l_ ? l_->len : 0; }
  bool empty() const noexcept { return size() == 0; }
  iterator begin() const noexcept { return iterator(size() ? l_->ptr : nullptr); }
  iterator end() const noexcept { return iterator(size() ? l_->ptr + l_->len : nullptr); }
  /// The element at `index`, absent past the end.
  view at(std::size_t index) const noexcept { return index < size() ? view(&l_->ptr[index]) : view(); }
  view operator[](std::size_t index) const noexcept { return at(index); }

 private:
  const guatiao_list* l_ = nullptr;
};

template <class D>
map_view reader<D>::as_map() const& noexcept {
  if (!is_map()) return map_view();
  return map_view(&self()->payload.map);
}

template <class D>
list_view reader<D>::as_list() const& noexcept {
  if (!is_list()) return list_view();
  return list_view(&self()->payload.list);
}

template <class D>
map_view reader<D>::as_map() const&& noexcept {
  static_assert(!detail::owns<D>::value, "guatiao: as_map() of a temporary value would dangle: name the value first");
  return static_cast<const reader&>(*this).as_map();
}

template <class D>
list_view reader<D>::as_list() const&& noexcept {
  static_assert(!detail::owns<D>::value, "guatiao: as_list() of a temporary value would dangle: name the value first");
  return static_cast<const reader&>(*this).as_list();
}

template <class D>
view reader<D>::find(std::string_view key) const noexcept {
  return as_map().find(key);
}

template <class D>
bool reader<D>::contains(std::string_view key) const noexcept {
  return !find(key).is_absent();
}

template <class D>
view reader<D>::at(std::size_t index) const noexcept {
  return as_list().at(index);
}

template <class D>
view reader<D>::operator[](std::string_view key) const noexcept {
  return find(key);
}

template <class D>
view reader<D>::operator[](const char* key) const noexcept {
  return find(key ? std::string_view(key) : std::string_view());
}

template <class D>
template <class I, detail::if_index<I>>
view reader<D>::operator[](I index) const noexcept {
  if constexpr (std::is_signed_v<I>) {
    if (index < 0) return view();
  }
  return at(static_cast<std::size_t>(index));
}

inline view error::detail() const noexcept { return view(detail_.get()); }

// ---- building -------------------------------------------------------------

/// A description of a tree to build: a scalar, a text, a list or a map of
/// further items, or a copy of a tree already built. `make` builds one in
/// an allocator; every setter and pusher takes one.
///
/// ```cpp
/// auto v = guatiao::make(guatiao::item::map({{"host", "10.0.0.1"}, {"port", 5900},
///                                            {"tags", guatiao::item::list({"a", "b"})}}));
/// ```
class item {
 public:
  struct number_text {
    std::string text;
    explicit number_text(std::string_view t) : text(t) {}
  };
  struct list_items {
    std::vector<item> items;
  };
  struct map_items {
    std::vector<std::pair<std::string, item>> items;
  };
  struct copy_of {
    const guatiao_value* node;
  };
  struct absent_marker {};

  /// Null.
  item() noexcept : v_(std::monostate{}) {}
  item(std::nullptr_t) noexcept : v_(std::monostate{}) {}
  item(bool b) noexcept : v_(b) {}
  template <class I, std::enable_if_t<detail::is_number_v<I> && std::is_signed_v<I>, int> = 0>
  item(I i) noexcept : v_(static_cast<std::int64_t>(i)) {}
  template <class I, std::enable_if_t<detail::is_number_v<I> && std::is_unsigned_v<I>, int> = 0>
  item(I i) noexcept : v_(static_cast<std::uint64_t>(i)) {}
  /// A character is not a number, and a pointer is not a truth value:
  /// say which is meant (`std::string(1, c)`, `int(c)`, `p != nullptr`).
  template <class C, std::enable_if_t<detail::is_char_v<C>, int> = 0>
  item(C) = delete;
  template <class T>
  item(T*) = delete;
  /// A finite double, as the shortest text reading back as it; a NaN or an
  /// infinity is refused when built.
  item(double d) noexcept : v_(d) {}
  item(float f) noexcept : v_(static_cast<double>(f)) {}
  /// Text and bytes are built in the item's own buffers, which `~item`
  /// zeroes over their whole capacity (so does the move of a string out of
  /// the caller's, which leaves the caller's wiped).
  item(const char* s) : v_(std::in_place_type<std::string>, s ? s : "") {}
  item(char* s) : v_(std::in_place_type<std::string>, s ? s : "") {}
  item(std::string_view s) : v_(std::in_place_type<std::string>, s) {}
  item(const std::string& s) : v_(s) {}
  item(std::string&& s) noexcept : v_(std::in_place_type<std::string>, std::move(s)) { detail::wipe_string(s); }
  item(bytes_view b) : v_(std::in_place_type<std::vector<std::uint8_t>>, b.begin(), b.end()) {}
  item(const item&) = default;
  item(item&& o) noexcept : v_(std::move(o.v_)) { o.wipe(); }
  item& operator=(const item& o) {
    if (this != &o) {
      wipe();
      v_ = o.v_;
    }
    return *this;
  }
  item& operator=(item&& o) noexcept {
    if (this != &o) {
      wipe();
      v_ = std::move(o.v_);
      o.wipe();
    }
    return *this;
  }
  ~item() { wipe(); }
  /// A deep copy of the tree `v` reads; `v` must outlive the build.
  item(view v) noexcept : v_(copy_of{v.raw()}) {}
  item(const value& v) noexcept;

  /// A number given as its text, stored verbatim (the JSON grammar, or
  /// refused when built).
  static item number(std::string_view text) { return item(number_text(text)); }
  static item bytes(bytes_view b) { return item(b); }
  static item list(std::initializer_list<item> items) { return item(list_items{std::vector<item>(items)}); }
  static item list_from(std::vector<item> items) { return item(list_items{std::move(items)}); }
  static item map(std::initializer_list<std::pair<std::string_view, item>> items) {
    map_items m;
    m.items.reserve(items.size());
    for (const auto& kv : items)
      m.items.emplace_back(std::piecewise_construct, std::forward_as_tuple(kv.first), std::forward_as_tuple(kv.second));
    return item(std::move(m));
  }
  static item map_from(std::vector<std::pair<std::string, item>> items) { return item(map_items{std::move(items)}); }
  /// The marker for nothing: what a lookup answers when it found nothing.
  static item absent() { return item(absent_marker{}); }

  /// Builds the tree into `out`, which holds nothing on entry and nothing
  /// after a failure.
  guatiao_status build(const guatiao_alloc* a, guatiao_value* out) const;

 private:
  using storage = std::variant<std::monostate, bool, std::int64_t, std::uint64_t, double, std::string,
                               number_text, std::vector<std::uint8_t>, list_items, map_items, copy_of,
                               absent_marker>;
  explicit item(number_text t) : v_(std::move(t)) {}
  explicit item(list_items t) : v_(std::move(t)) {}
  explicit item(map_items t) : v_(std::move(t)) {}
  explicit item(absent_marker t) : v_(t) {}
  /// Zeroes every string and byte buffer this item holds, over its whole
  /// capacity, and empties them (what a move leaves behind included).
  void wipe() noexcept {
    switch (v_.index()) {
      case 5: detail::wipe_string(*std::get_if<std::string>(&v_)); break;
      case 6: detail::wipe_string(std::get_if<number_text>(&v_)->text); break;
      case 7: detail::wipe_bytes(*std::get_if<std::vector<std::uint8_t>>(&v_)); break;
      case 8:
        for (item& x : std::get_if<list_items>(&v_)->items) x.wipe();
        break;
      case 9:
        for (auto& kv : std::get_if<map_items>(&v_)->items) {
          detail::wipe_string(kv.first);
          kv.second.wipe();
        }
        break;
      default: break;
    }
  }
  storage v_;
};

/// The owner of one tree: a root node, freed when this is destroyed.
/// Move-only; `clone()` copies. A moved-from value is ABSENT.
class value : public reader<value> {
 public:
  /// ABSENT.
  value() noexcept : node_(detail::blank()) {}
  value(value&& o) noexcept : node_(o.node_) { o.node_ = detail::blank(); }
  value& operator=(value&& o) noexcept {
    if (this != &o) {
      guatiao_value_free(&node_);
      node_ = o.node_;
      o.node_ = detail::blank();
    }
    return *this;
  }
  value(const value&) = delete;
  value& operator=(const value&) = delete;
  ~value() { guatiao_value_free(&node_); }

  /// Takes over a root node a call wrote: this value frees it.
  static value adopt(const guatiao_value& raw) noexcept {
    value v;
    v.node_ = raw;
    return v;
  }
  /// Gives the root node up: the caller frees it (or hands it over), and
  /// this value is ABSENT.
  guatiao_value release() noexcept {
    guatiao_value out = node_;
    node_ = detail::blank();
    return out;
  }

  static value null() noexcept {
    value v;
    v.node_.tag = GUATIAO_NULL;
    return v;
  }

  const guatiao_value* address() const noexcept { return &node_; }
  guatiao_value* raw() noexcept { return &node_; }
  const guatiao_value* raw() const noexcept { return &node_; }
  view get() const noexcept { return view(&node_); }
  operator view() const noexcept { return get(); }

  using reader<value>::operator[];
  /// The writable node under `key` (a map) or at `index` (a list); a null
  /// node when there is none.
  node operator[](std::string_view key) noexcept;
  node operator[](const char* key) noexcept;
  template <class I, detail::if_index<I> = 0>
  node operator[](I index) noexcept;
  /// The root as a writable node.
  node ref() noexcept;

  // Writes, as on `node`; the root's own allocator grows it.
  result<void> try_set(std::string_view key, value&& v);
  result<void> try_set(std::string_view key, const item& x);
  result<bool> try_erase(std::string_view key);
  result<void> try_push(value&& v);
  result<void> try_push(const item& x);
  result<void> try_erase_at(std::size_t index);
  result<void> try_clear();
  /// Overwrites with zeros every byte this tree owns, in whatever allocator
  /// each part lives, then frees the tree and leaves this value null. False,
  /// and nothing done, while a `reveal` callback runs.
  bool wipe() noexcept {
    if (detail::revealing()) return false;
    (void)guatiao_value_wipe(&node_);
    return true;
  }
#if GUATIAO_EXCEPTIONS
  value& set(std::string_view key, value&& v) { return try_set(key, std::move(v)).value(), *this; }
  value& set(std::string_view key, const item& x) { return try_set(key, x).value(), *this; }
  bool erase(std::string_view key) { return try_erase(key).value(); }
  value& push(value&& v) { return try_push(std::move(v)).value(), *this; }
  value& push(const item& x) { return try_push(x).value(), *this; }
  void erase_at(std::size_t index) { try_erase_at(index).value(); }
  void clear() { try_clear().value(); }
#endif

 private:
  guatiao_value node_;
};

inline item::item(const value& v) noexcept : v_(copy_of{v.raw()}) {}

/// Builds `x` in `alloc`.
inline result<value> try_make(const item& x, const guatiao_alloc* alloc = default_alloc()) {
  guatiao_value out = detail::blank();
  guatiao_status s = x.build(alloc, &out);
  if (s != GUATIAO_OK) return detail::error_of(s, "the value could not be built");
  return value::adopt(out);
}
#if GUATIAO_EXCEPTIONS
inline value make(const item& x, const guatiao_alloc* alloc = default_alloc()) {
  return try_make(x, alloc).value();
}
#endif

/// A writable place inside a tree: a `guatiao_value *` and the allocator
/// to grow it through when the node records none. Like an iterator, it is
/// valid until the container holding it changes (a set or a push on its
/// parent may move the array it sits in). Its writes go through the
/// allocator the node records, so a tree it grows stays in one allocator.
class node : public reader<node> {
 public:
  constexpr node() noexcept = default;
  constexpr node(guatiao_value* n, const guatiao_alloc* fallback = nullptr) noexcept : n_(n), fallback_(fallback) {}

  const guatiao_value* address() const noexcept { return n_; }
  guatiao_value* raw() const noexcept { return n_; }
  view get() const noexcept { return view(n_); }
  operator view() const noexcept { return get(); }
  explicit operator bool() const noexcept { return n_ != nullptr; }

  /// The allocator a write here builds through: the one the node records,
  /// else the one this node was given, else `default_alloc()`.
  const guatiao_alloc* alloc() const noexcept {
    const guatiao_alloc* a = n_ ? detail::recorded(*n_) : nullptr;
    if (a) return a;
    return fallback_ ? fallback_ : default_alloc();
  }

  using reader<node>::operator[];
  node child(std::string_view key) const noexcept {
    if (!n_ || n_->tag != GUATIAO_MAP) return {};
    guatiao_map& m = n_->payload.map;
    for (std::size_t i = 0; i < m.len; ++i)
      if (detail::text(m.ptr[i].key) == key) return {&m.ptr[i].value, alloc()};
    return {};
  }
  node child(std::size_t index) const noexcept {
    if (!n_ || n_->tag != GUATIAO_LIST || index >= n_->payload.list.len) return {};
    return {&n_->payload.list.ptr[index], alloc()};
  }
  node operator[](std::string_view key) noexcept { return child(key); }
  node operator[](const char* key) noexcept { return child(key ? std::string_view(key) : std::string_view()); }
  template <class I, detail::if_index<I> = 0>
  node operator[](I index) noexcept {
    if constexpr (std::is_signed_v<I>) {
      if (index < 0) return {};
    }
    return child(static_cast<std::size_t>(index));
  }

  /// Stores `v` under `key` in a map, moving it (`v` is ABSENT after);
  /// replaces an entry in place. A refusal leaves `v` as it was. `v` is not
  /// the tree holding this node.
  result<void> try_set(std::string_view key, value&& v) const {
    if (detail::revealing()) return detail::revealed_now();
    if (!n_) return detail::error_of(GUATIAO_ERR_NULL);
    guatiao_status s = guatiao_map_set(alloc(), n_, detail::str(key), v.raw());
    if (s != GUATIAO_OK) return detail::error_of(s);
    v = value();  // what the call left behind owns nothing
    return {};
  }
  /// Builds `x` through this node's allocator and stores it under `key`.
  result<void> try_set(std::string_view key, const item& x) const {
    if (detail::revealing()) return detail::revealed_now();
    if (!n_) return detail::error_of(GUATIAO_ERR_NULL);
    if (n_->tag != GUATIAO_MAP) return detail::error_of(GUATIAO_ERR_WRONG_KIND);
    guatiao_value built = detail::blank();
    guatiao_status s = x.build(alloc(), &built);
    if (s != GUATIAO_OK) return detail::error_of(s, "the value could not be built");
    value v = value::adopt(built);
    return try_set(key, std::move(v));
  }
  /// Removes `key` from a map: false when there was none.
  result<bool> try_erase(std::string_view key) const {
    if (detail::revealing()) return detail::revealed_now();
    if (!n_) return detail::error_of(GUATIAO_ERR_NULL);
    guatiao_status s = guatiao_map_discard(n_, detail::str(key));
    if (s == GUATIAO_ERR_NOT_FOUND) return false;
    if (s != GUATIAO_OK) return detail::error_of(s);
    return true;
  }
  /// Appends `v` to a list, moving it (`v` is ABSENT after). A refusal
  /// leaves `v` as it was. `v` is not the tree holding this node.
  result<void> try_push(value&& v) const {
    if (detail::revealing()) return detail::revealed_now();
    if (!n_) return detail::error_of(GUATIAO_ERR_NULL);
    guatiao_status s = guatiao_list_push(alloc(), n_, v.raw());
    if (s != GUATIAO_OK) return detail::error_of(s);
    v = value();
    return {};
  }
  result<void> try_push(const item& x) const {
    if (detail::revealing()) return detail::revealed_now();
    if (!n_) return detail::error_of(GUATIAO_ERR_NULL);
    if (n_->tag != GUATIAO_LIST) return detail::error_of(GUATIAO_ERR_WRONG_KIND);
    guatiao_value built = detail::blank();
    guatiao_status s = x.build(alloc(), &built);
    if (s != GUATIAO_OK) return detail::error_of(s, "the value could not be built");
    value v = value::adopt(built);
    return try_push(std::move(v));
  }
  /// Removes and frees a list's element at `index`.
  result<void> try_erase_at(std::size_t index) const {
    if (detail::revealing()) return detail::revealed_now();
    if (!n_) return detail::error_of(GUATIAO_ERR_NULL);
    return detail::check(guatiao_list_discard(n_, index));
  }
  /// Empties a map or a list, keeping its capacity.
  result<void> try_clear() const {
    if (detail::revealing()) return detail::revealed_now();
    if (!n_) return detail::error_of(GUATIAO_ERR_NULL);
    if (n_->tag == GUATIAO_MAP) return detail::check(guatiao_map_clear(n_));
    if (n_->tag == GUATIAO_LIST) return detail::check(guatiao_list_clear(n_));
    return detail::error_of(GUATIAO_ERR_WRONG_KIND);
  }
  /// Copies every entry of the map `src` into this map, replacing
  /// collisions.
  result<void> try_update(view src) const {
    if (detail::revealing()) return detail::revealed_now();
    if (!n_) return detail::error_of(GUATIAO_ERR_NULL);
    return detail::check(guatiao_map_copy_from(alloc(), n_, src.raw()));
  }
  /// Appends text to a STRING.
  result<void> try_append(std::string_view text) const {
    if (detail::revealing()) return detail::revealed_now();
    if (!n_) return detail::error_of(GUATIAO_ERR_NULL);
    return detail::check(guatiao_string_push(alloc(), n_, detail::str(text)));
  }
  /// Appends bytes to a BYTES value.
  result<void> try_append(bytes_view bytes) const {
    if (detail::revealing()) return detail::revealed_now();
    if (!n_) return detail::error_of(GUATIAO_ERR_NULL);
    return detail::check(guatiao_buffer_push(alloc(), n_, bytes.raw()));
  }
  /// Replaces this node with `v`, freeing what it held; false, and `v`
  /// untouched, while a `reveal` callback runs. `v` is not the tree holding
  /// this node.
  bool assign(value&& v) const noexcept {
    if (!n_) return true;
    if (detail::revealing()) return false;
    guatiao_value_free(n_);
    *n_ = v.release();
    return true;
  }
  /// Moves this node out, leaving NULL in its place (an ABSENT is never
  /// stored inside a container).
  value take() const noexcept {
    if (!n_) return value();
    value out = value::adopt(*n_);
    *n_ = detail::blank();
    n_->tag = GUATIAO_NULL;
    return out;
  }

#if GUATIAO_EXCEPTIONS
  const node& set(std::string_view key, value&& v) const { return try_set(key, std::move(v)).value(), *this; }
  const node& set(std::string_view key, const item& x) const { return try_set(key, x).value(), *this; }
  bool erase(std::string_view key) const { return try_erase(key).value(); }
  const node& push(value&& v) const { return try_push(std::move(v)).value(), *this; }
  const node& push(const item& x) const { return try_push(x).value(), *this; }
  void erase_at(std::size_t index) const { try_erase_at(index).value(); }
  void clear() const { try_clear().value(); }
  void update(view src) const { try_update(src).value(); }
  void append(std::string_view text) const { try_append(text).value(); }
  void append(bytes_view bytes) const { try_append(bytes).value(); }
#endif

 private:
  guatiao_value* n_ = nullptr;
  const guatiao_alloc* fallback_ = nullptr;
};

inline node value::ref() noexcept { return node(&node_); }
inline node value::operator[](std::string_view key) noexcept { return ref().child(key); }
inline node value::operator[](const char* key) noexcept { return ref()[key]; }
template <class I, detail::if_index<I>>
node value::operator[](I index) noexcept {
  return ref()[index];
}
inline result<void> value::try_set(std::string_view key, value&& v) { return ref().try_set(key, std::move(v)); }
inline result<void> value::try_set(std::string_view key, const item& x) { return ref().try_set(key, x); }
inline result<bool> value::try_erase(std::string_view key) { return ref().try_erase(key); }
inline result<void> value::try_push(value&& v) { return ref().try_push(std::move(v)); }
inline result<void> value::try_push(const item& x) { return ref().try_push(x); }
inline result<void> value::try_erase_at(std::size_t index) { return ref().try_erase_at(index); }
inline result<void> value::try_clear() { return ref().try_clear(); }

/// A writable map inside a tree: a node known to be a map. What a kind's
/// slot is LENT as a map arrives as one, valid for the call.
class map_ref : public reader<map_ref> {
 public:
  map_ref() noexcept = default;
  /// Over `n`, which must be a map node.
  explicit map_ref(node n) noexcept : n_(n) {}
  const guatiao_value* address() const noexcept { return n_.raw(); }
  node as_node() const noexcept { return n_; }
  map_view get() const noexcept { return n_.as_map(); }
  operator map_view() const noexcept { return get(); }
  operator view() const noexcept { return n_.get(); }
  const guatiao_alloc* alloc() const noexcept { return n_.alloc(); }
  map_view::iterator begin() const noexcept { return get().begin(); }
  map_view::iterator end() const noexcept { return get().end(); }
  std::vector<std::string_view> keys() const { return get().keys(); }
  using reader<map_ref>::operator[];
  node operator[](std::string_view key) noexcept { return n_.child(key); }
  node operator[](const char* key) noexcept { return n_[key]; }

  result<void> try_set(std::string_view key, value&& v) const { return n_.try_set(key, std::move(v)); }
  result<void> try_set(std::string_view key, const item& x) const { return n_.try_set(key, x); }
  result<bool> try_erase(std::string_view key) const { return n_.try_erase(key); }
  result<void> try_clear() const { return n_.try_clear(); }
  result<void> try_update(view src) const { return n_.try_update(src); }
#if GUATIAO_EXCEPTIONS
  const map_ref& set(std::string_view key, value&& v) const { return n_.set(key, std::move(v)), *this; }
  const map_ref& set(std::string_view key, const item& x) const { return n_.set(key, x), *this; }
  bool erase(std::string_view key) const { return n_.erase(key); }
  void clear() const { n_.clear(); }
  void update(view src) const { n_.update(src); }
#endif

 private:
  node n_;
};

/// A writable list inside a tree: a node known to be a list.
class list_ref : public reader<list_ref> {
 public:
  list_ref() noexcept = default;
  explicit list_ref(node n) noexcept : n_(n) {}
  const guatiao_value* address() const noexcept { return n_.raw(); }
  node as_node() const noexcept { return n_; }
  list_view get() const noexcept { return n_.as_list(); }
  operator list_view() const noexcept { return get(); }
  operator view() const noexcept { return n_.get(); }
  const guatiao_alloc* alloc() const noexcept { return n_.alloc(); }
  list_view::iterator begin() const noexcept { return get().begin(); }
  list_view::iterator end() const noexcept { return get().end(); }
  using reader<list_ref>::operator[];
  template <class I, detail::if_index<I> = 0>
  node operator[](I index) noexcept {
    return n_[index];
  }

  result<void> try_push(value&& v) const { return n_.try_push(std::move(v)); }
  result<void> try_push(const item& x) const { return n_.try_push(x); }
  result<void> try_erase_at(std::size_t index) const { return n_.try_erase_at(index); }
  result<void> try_clear() const { return n_.try_clear(); }
#if GUATIAO_EXCEPTIONS
  const list_ref& push(value&& v) const { return n_.push(std::move(v)), *this; }
  const list_ref& push(const item& x) const { return n_.push(x), *this; }
  void erase_at(std::size_t index) const { n_.erase_at(index); }
  void clear() const { n_.clear(); }
#endif

 private:
  node n_;
};

/// An owned map: a value that is always a map. What a kind's slot answers
/// as a map, or is handed over as one.
class map : public reader<map> {
 public:
  /// An empty map growing through `alloc`; it allocates nothing until an
  /// entry is set.
  explicit map(const guatiao_alloc* alloc = default_alloc()) noexcept {
    guatiao_value v = detail::blank();
    v.tag = GUATIAO_MAP;
    v.payload.map.alloc = alloc;
    v_ = value::adopt(v);
  }
  /// The map of `entries`, built in `alloc`. (Only a list of pairs: since
  /// C++20 `{"k", "v"}` is also a `std::string_view` of two pointers, so
  /// an `item` overload would make every braced call ambiguous; build an
  /// `item` with `try_make` and `from`.)
  static result<map> try_of(std::initializer_list<std::pair<std::string_view, item>> entries,
                            const guatiao_alloc* alloc = default_alloc()) {
    auto v = try_make(item::map(entries), alloc);
    if (!v) return v.error();
    return from(std::move(*v));
  }
#if GUATIAO_EXCEPTIONS
  map(std::initializer_list<std::pair<std::string_view, item>> entries, const guatiao_alloc* alloc = default_alloc())
      : map(try_of(entries, alloc).value()) {}
#endif
  /// `v` as a map; anything else is WRONG_KIND, and stays the caller's.
  static result<map> from(value&& v) {
    if (!v.is_map()) return detail::error_of(GUATIAO_ERR_WRONG_KIND, "not a map");
    map m(nullptr);
    m.v_ = std::move(v);
    return m;
  }
  /// Takes over a map container a call wrote.
  static map adopt(const guatiao_map& raw) noexcept {
    map m(nullptr);
    guatiao_value v = detail::blank();
    v.tag = GUATIAO_MAP;
    v.payload.map = raw;
    m.v_ = value::adopt(v);
    return m;
  }
  /// Gives the container up, leaving this an empty map with no allocator.
  guatiao_map release() noexcept {
    if (!v_.is_map()) return guatiao_map{};
    guatiao_map out = v_.raw()->payload.map;
    v_.raw()->payload.map = guatiao_map{};
    return out;
  }

  const guatiao_value* address() const noexcept { return v_.raw(); }
  map_view get() const noexcept { return v_.as_map(); }
  operator map_view() const noexcept { return get(); }
  operator view() const noexcept { return v_.get(); }
  map_ref ref() noexcept { return map_ref(v_.ref()); }
  /// The value, a map.
  value into_value() && noexcept { return std::move(v_); }
  operator value() && noexcept { return std::move(v_); }
  map_view::iterator begin() const noexcept { return get().begin(); }
  map_view::iterator end() const noexcept { return get().end(); }
  std::vector<std::string_view> keys() const { return get().keys(); }
  using reader<map>::operator[];
  node operator[](std::string_view key) noexcept { return v_[key]; }
  node operator[](const char* key) noexcept { return v_[key]; }

  result<void> try_set(std::string_view key, value&& v) { return v_.try_set(key, std::move(v)); }
  result<void> try_set(std::string_view key, const item& x) { return v_.try_set(key, x); }
  result<bool> try_erase(std::string_view key) { return v_.try_erase(key); }
  result<void> try_clear() { return v_.try_clear(); }
  /// Overwrites with zeros every byte this map owns, in whatever allocator
  /// each part lives, then frees it and leaves this an empty map
  /// recording the same allocator.
  bool wipe() noexcept {
    const guatiao_alloc* a = v_.is_map() ? v_.raw()->payload.map.alloc : nullptr;
    if (!v_.wipe()) return false;
    *v_.raw() = detail::blank();
    v_.raw()->tag = GUATIAO_MAP;
    v_.raw()->payload.map.alloc = a;
    return true;
  }
#if GUATIAO_EXCEPTIONS
  map& set(std::string_view key, value&& v) { return v_.set(key, std::move(v)), *this; }
  map& set(std::string_view key, const item& x) { return v_.set(key, x), *this; }
  bool erase(std::string_view key) { return v_.erase(key); }
  void clear() { v_.clear(); }
#endif

 private:
  value v_;
};

/// An owned list: a value that is always a list.
class list : public reader<list> {
 public:
  explicit list(const guatiao_alloc* alloc = default_alloc()) noexcept {
    guatiao_value v = detail::blank();
    v.tag = GUATIAO_LIST;
    v.payload.list.alloc = alloc;
    v_ = value::adopt(v);
  }
  /// The list of `items`, built in `alloc`.
  static result<list> try_of(std::initializer_list<item> items, const guatiao_alloc* alloc = default_alloc()) {
    auto v = try_make(item::list(items), alloc);
    if (!v) return v.error();
    return from(std::move(*v));
  }
#if GUATIAO_EXCEPTIONS
  list(std::initializer_list<item> items, const guatiao_alloc* alloc = default_alloc())
      : list(try_of(items, alloc).value()) {}
#endif
  static result<list> from(value&& v) {
    if (!v.is_list()) return detail::error_of(GUATIAO_ERR_WRONG_KIND, "not a list");
    list l(nullptr);
    l.v_ = std::move(v);
    return l;
  }
  static list adopt(const guatiao_list& raw) noexcept {
    list l(nullptr);
    guatiao_value v = detail::blank();
    v.tag = GUATIAO_LIST;
    v.payload.list = raw;
    l.v_ = value::adopt(v);
    return l;
  }
  guatiao_list release() noexcept {
    if (!v_.is_list()) return guatiao_list{};
    guatiao_list out = v_.raw()->payload.list;
    v_.raw()->payload.list = guatiao_list{};
    return out;
  }

  const guatiao_value* address() const noexcept { return v_.raw(); }
  list_view get() const noexcept { return v_.as_list(); }
  operator list_view() const noexcept { return get(); }
  operator view() const noexcept { return v_.get(); }
  list_ref ref() noexcept { return list_ref(v_.ref()); }
  value into_value() && noexcept { return std::move(v_); }
  operator value() && noexcept { return std::move(v_); }
  list_view::iterator begin() const noexcept { return get().begin(); }
  list_view::iterator end() const noexcept { return get().end(); }
  using reader<list>::operator[];
  template <class I, detail::if_index<I> = 0>
  node operator[](I index) noexcept {
    return v_[index];
  }

  result<void> try_push(value&& v) { return v_.try_push(std::move(v)); }
  result<void> try_push(const item& x) { return v_.try_push(x); }
  result<void> try_erase_at(std::size_t index) { return v_.try_erase_at(index); }
  result<void> try_clear() { return v_.try_clear(); }
  /// Overwrites with zeros every byte this list owns, in whatever allocator
  /// each part lives, then frees it and leaves this an empty list
  /// recording the same allocator.
  bool wipe() noexcept {
    const guatiao_alloc* a = v_.is_list() ? v_.raw()->payload.list.alloc : nullptr;
    if (!v_.wipe()) return false;
    *v_.raw() = detail::blank();
    v_.raw()->tag = GUATIAO_LIST;
    v_.raw()->payload.list.alloc = a;
    return true;
  }
#if GUATIAO_EXCEPTIONS
  list& push(value&& v) { return v_.push(std::move(v)), *this; }
  list& push(const item& x) { return v_.push(x), *this; }
  void erase_at(std::size_t index) { v_.erase_at(index); }
  void clear() { v_.clear(); }
#endif

 private:
  value v_;
};

// ---- the definitions that needed `value` -----------------------------------

inline error::error(status code, std::string message, guatiao_value detail)
    : code_(code), message_(std::move(message)) {
  if (detail.tag == GUATIAO_ABSENT) return;
  auto* held = new (std::nothrow) guatiao_value(detail);
  if (!held) {
    guatiao_value_free(&detail);
    return;
  }
  detail_ = std::shared_ptr<guatiao_value>(held, [](guatiao_value* v) {
    guatiao_value_free(v);
    delete v;
  });
}

template <class D>
result<value> reader<D>::try_clone(const guatiao_alloc* alloc) const {
  guatiao_value out = detail::blank();
  guatiao_status s = guatiao_value_clone(alloc, self(), &out);
  if (s != GUATIAO_OK) return detail::error_of(s, "the value could not be copied");
  return value::adopt(out);
}

#if GUATIAO_EXCEPTIONS
template <class D>
value reader<D>::clone(const guatiao_alloc* alloc) const {
  return try_clone(alloc).value();
}
#endif

inline guatiao_status item::build(const guatiao_alloc* a, guatiao_value* out) const {
  *out = detail::blank();
  struct builder {
    const guatiao_alloc* a;
    guatiao_value* out;
    guatiao_status operator()(std::monostate) const { return guatiao_value_null(out); }
    guatiao_status operator()(absent_marker) const { return guatiao_value_absent(out); }
    guatiao_status operator()(bool b) const { return guatiao_value_bool(b, out); }
    guatiao_status operator()(std::int64_t i) const {
      std::string t = detail::text_of_integer(i);
      guatiao_status s = guatiao_value_number(a, detail::str(t), out);
      detail::wipe_string(t);
      return s;
    }
    guatiao_status operator()(std::uint64_t i) const {
      std::string t = detail::text_of_integer(i);
      guatiao_status s = guatiao_value_number(a, detail::str(t), out);
      detail::wipe_string(t);
      return s;
    }
    guatiao_status operator()(double d) const {
      std::string t = detail::text_of(d);
      if (t.empty()) return GUATIAO_ERR_BAD_VALUE;
      guatiao_status s = guatiao_value_number(a, detail::str(t), out);
      detail::wipe_string(t);
      return s;
    }
    guatiao_status operator()(const std::string& s) const { return guatiao_value_string(a, detail::str(s), out); }
    guatiao_status operator()(const number_text& n) const { return guatiao_value_number(a, detail::str(n.text), out); }
    guatiao_status operator()(const std::vector<std::uint8_t>& b) const {
      return guatiao_value_bytes(a, bytes_view(b).raw(), out);
    }
    guatiao_status operator()(const list_items& l) const {
      guatiao_status s = guatiao_value_list(a, out);
      if (s != GUATIAO_OK) return s;
      for (const item& x : l.items) {
        guatiao_value child = detail::blank();
        s = x.build(a, &child);
        if (s == GUATIAO_OK) s = guatiao_list_push(a, out, &child);
        if (s != GUATIAO_OK) {
          guatiao_value_free(&child);
          guatiao_value_free(out);
          *out = detail::blank();
          return s;
        }
      }
      return GUATIAO_OK;
    }
    guatiao_status operator()(const map_items& m) const {
      guatiao_status s = guatiao_value_map(a, out);
      if (s != GUATIAO_OK) return s;
      for (const auto& kv : m.items) {
        guatiao_value child = detail::blank();
        s = kv.second.build(a, &child);
        if (s == GUATIAO_OK) s = guatiao_map_set(a, out, detail::str(kv.first), &child);
        if (s != GUATIAO_OK) {
          guatiao_value_free(&child);
          guatiao_value_free(out);
          *out = detail::blank();
          return s;
        }
      }
      return GUATIAO_OK;
    }
    guatiao_status operator()(copy_of c) const {
      if (!c.node) return guatiao_value_absent(out);
      return guatiao_value_clone(a, c.node, out);
    }
  };
  guatiao_status s = std::visit(builder{a, out}, v_);
  if (s != GUATIAO_OK) *out = detail::blank();
  return s;
}

namespace detail {

/// Whether two nodes are equal, by the rule `operator==` states; a loop
/// over an explicit stack, so a deep tree costs no native stack.
inline bool equal_nodes(const guatiao_value* a, const guatiao_value* b) {
  struct pair {
    const guatiao_value* a;
    const guatiao_value* b;
  };
  std::vector<pair> todo;
  pair cur{a, b};
  for (;;) {
    const guatiao_value* x = cur.a;
    const guatiao_value* y = cur.b;
    std::uint32_t tx = x ? x->tag : GUATIAO_ABSENT;
    std::uint32_t ty = y ? y->tag : GUATIAO_ABSENT;
    if (tx != ty) return false;
    switch (tx) {
      case GUATIAO_BOOL:
        if (x->payload.b != y->payload.b) return false;
        break;
      case GUATIAO_NUMBER:
        if (text(x->payload.number) != text(y->payload.number)) return false;
        break;
      case GUATIAO_STRING:
        if (text(x->payload.text) != text(y->payload.text)) return false;
        break;
      case GUATIAO_BYTES:
        if (bytes_view(x->payload.bytes.ptr, x->payload.bytes.len) !=
            bytes_view(y->payload.bytes.ptr, y->payload.bytes.len))
          return false;
        break;
      case GUATIAO_LIST:
        if (x->payload.list.len != y->payload.list.len) return false;
        for (std::size_t i = x->payload.list.len; i-- > 0;)
          todo.push_back({&x->payload.list.ptr[i], &y->payload.list.ptr[i]});
        break;
      case GUATIAO_MAP:
        if (x->payload.map.len != y->payload.map.len) return false;
        for (std::size_t i = x->payload.map.len; i-- > 0;) {
          if (text(x->payload.map.ptr[i].key) != text(y->payload.map.ptr[i].key)) return false;
          todo.push_back({&x->payload.map.ptr[i].value, &y->payload.map.ptr[i].value});
        }
        break;
      default: break;
    }
    if (todo.empty()) return true;
    cur = todo.back();
    todo.pop_back();
  }
}

/// What one node owns: its buffer's length, capacity and allocator.
struct owned {
  std::size_t len;
  std::size_t cap;
  const guatiao_alloc* alloc;
  bool has;
};

inline owned owned_by(const guatiao_value& n) noexcept {
  switch (n.tag) {
    case GUATIAO_STRING: return {n.payload.text.len, n.payload.text.cap, n.payload.text.alloc, true};
    case GUATIAO_NUMBER: return {n.payload.number.len, n.payload.number.cap, n.payload.number.alloc, true};
    case GUATIAO_BYTES: return {n.payload.bytes.len, n.payload.bytes.cap, n.payload.bytes.alloc, true};
    case GUATIAO_LIST: return {n.payload.list.len, n.payload.list.cap, n.payload.list.alloc, true};
    case GUATIAO_MAP: return {n.payload.map.len, n.payload.map.cap, n.payload.map.alloc, true};
    default: return {0, 0, nullptr, false};
  }
}

/// Whether a buffer needs nothing of anyone but `home`: owned through it,
/// or empty and owning nothing. A literal or a borrow (`len > 0`,
/// `cap == 0`) is someone else's memory.
inline bool at_home(std::size_t len, std::size_t cap, const guatiao_alloc* alloc,
                    const guatiao_alloc* home) noexcept {
  if (cap == 0) return len == 0;
  return alloc == home;
}

/// Whether every buffer under `root`, keys included, is at home in `home`.
inline bool lives_in(const guatiao_value& root, const guatiao_alloc* home) {
  std::vector<const guatiao_value*> todo{&root};
  while (!todo.empty()) {
    const guatiao_value* n = todo.back();
    todo.pop_back();
    owned o = owned_by(*n);
    if (o.has && !at_home(o.len, o.cap, o.alloc, home)) return false;
    if (n->tag == GUATIAO_LIST) {
      for (std::size_t i = 0; i < n->payload.list.len; ++i) todo.push_back(&n->payload.list.ptr[i]);
    } else if (n->tag == GUATIAO_MAP) {
      for (std::size_t i = 0; i < n->payload.map.len; ++i) {
        const guatiao_string& k = n->payload.map.ptr[i].key;
        if (!at_home(k.len, k.cap, k.alloc, home)) return false;
        todo.push_back(&n->payload.map.ptr[i].value);
      }
    }
  }
  return true;
}

/// Moves the tree at `root` into `home` when anything in it lives
/// elsewhere, overwriting each block it leaves; blocks in the library's
/// wiping allocator stay there.
inline guatiao_status settle(guatiao_value& root, const guatiao_alloc* home) noexcept {
  if (!home) return GUATIAO_OK;
  return guatiao_value_make_local(&root, home);
}

}  // namespace detail

inline bool operator==(view a, view b) { return detail::equal_nodes(a.raw(), b.raw()); }

}  // namespace GUATIAO_ABI
}  // namespace guatiao

#endif  // GUATIAO_VALUE_HPP
