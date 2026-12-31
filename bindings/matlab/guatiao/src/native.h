/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * The exports the gateway calls, resolved at run time from the library a
 * session names: one function pointer per export in a table per library,
 * and a `static inline` caller per export.
 *
 * Each list entry is X(return type, name, parameters, arguments, feature):
 * a feature of "" is an export every build has, checked when the library
 * is opened; any other is reported missing by name when it is first used.
 * This file includes no MEX header, so the loader can include <windows.h>.
 */

#ifndef GT_MX_NATIVE_H
#define GT_MX_NATIVE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#include "guatiao.h"
#include "guatiao_intake.h"
#include "guatiao_serde.h"

#define GT_TEXT_FORMS(X, form)                                                                  \
  X(guatiao_status, guatiao_##form##_parse,                                                    \
    (const guatiao_alloc *alloc, guatiao_str text, guatiao_##form *out, guatiao_text_error *e), \
    (alloc, text, out, e), "")                                                                  \
  X(guatiao_status, guatiao_##form##_format,                                                   \
    (const guatiao_alloc *alloc, const guatiao_##form *f, guatiao_value *out), (alloc, f, out), "") \
  X(guatiao_status, guatiao_##form##_normalize,                                                \
    (const guatiao_alloc *alloc, guatiao_str text, guatiao_value *out, guatiao_text_error *e),   \
    (alloc, text, out, e), "")

#define GT_CORE(X)                                                                              \
  X(guatiao_status, guatiao_alloc_wiping, (guatiao_alloc *out), (out), "")                      \
  X(bool, guatiao_alloc_is_wiping, (const guatiao_alloc *alloc), (alloc), "")                   \
  X(bool, guatiao_value_is_sensitive, (const guatiao_value *value), (value), "")                \
  X(guatiao_status, guatiao_value_wipe, (guatiao_value *v), (v), "")                            \
  X(guatiao_status, guatiao_value_free, (guatiao_value *v), (v), "")                           \
  X(guatiao_status, guatiao_value_clone,                                                       \
    (const guatiao_alloc *alloc, const guatiao_value *src, guatiao_value *out), (alloc, src, out), "") \
  X(guatiao_status, guatiao_value_make_local,                                                  \
    (guatiao_value *v, const guatiao_alloc *alloc), (v, alloc), "")                             \
  X(guatiao_status, guatiao_map_settle_lent,                                                   \
    (guatiao_value *node, const guatiao_alloc *home), (node, home), "")                         \
  X(guatiao_status, guatiao_value_null, (guatiao_value *out), (out), "")                       \
  X(guatiao_status, guatiao_value_absent, (guatiao_value *out), (out), "")                     \
  X(guatiao_status, guatiao_value_bool, (bool b, guatiao_value *out), (b, out), "")            \
  X(guatiao_status, guatiao_value_map, (const guatiao_alloc *alloc, guatiao_value *out), (alloc, out), "") \
  X(guatiao_status, guatiao_value_list, (const guatiao_alloc *alloc, guatiao_value *out), (alloc, out), "") \
  X(guatiao_status, guatiao_value_string,                                                      \
    (const guatiao_alloc *alloc, guatiao_str text, guatiao_value *out), (alloc, text, out), "") \
  X(guatiao_status, guatiao_value_number,                                                      \
    (const guatiao_alloc *alloc, guatiao_str text, guatiao_value *out), (alloc, text, out), "") \
  X(guatiao_status, guatiao_value_bytes,                                                       \
    (const guatiao_alloc *alloc, guatiao_bytes data, guatiao_value *out), (alloc, data, out), "") \
  X(guatiao_status, guatiao_map_set,                                                           \
    (const guatiao_alloc *alloc, guatiao_value *node, guatiao_str key, guatiao_value *value),   \
    (alloc, node, key, value), "")                                                              \
  X(guatiao_status, guatiao_map_discard, (guatiao_value *node, guatiao_str key), (node, key), "") \
  X(guatiao_status, guatiao_map_clear, (guatiao_value *node), (node), "")                      \
  X(guatiao_status, guatiao_map_copy_from,                                                     \
    (const guatiao_alloc *alloc, guatiao_value *dst, const guatiao_value *src), (alloc, dst, src), "") \
  X(guatiao_status, guatiao_list_push,                                                         \
    (const guatiao_alloc *alloc, guatiao_value *node, guatiao_value *value), (alloc, node, value), "") \
  X(guatiao_status, guatiao_list_discard, (guatiao_value *node, size_t index), (node, index), "") \
  X(guatiao_status, guatiao_list_clear, (guatiao_value *node), (node), "")                     \
  X(guatiao_status, guatiao_schema_validate,                                                   \
    (const guatiao_value *schema, const guatiao_value *config, const guatiao_alloc *alloc,      \
     guatiao_value *out_error),                                                                 \
    (schema, config, alloc, out_error), "")                                                     \
  X(guatiao_status, guatiao_schema_redact,                                                     \
    (const guatiao_value *schema, const guatiao_value *value, guatiao_str placeholder,          \
     const guatiao_alloc *alloc, guatiao_value *out),                                           \
    (schema, value, placeholder, alloc, out), "")                                               \
  X(guatiao_status, guatiao_schema_unredact,                                                   \
    (const guatiao_value *schema, const guatiao_value *submitted, const guatiao_value *stored,  \
     guatiao_str placeholder, const guatiao_alloc *alloc, guatiao_value *out,                   \
     guatiao_value *out_error),                                                                 \
    (schema, submitted, stored, placeholder, alloc, out, out_error), "")                        \
  X(guatiao_status, guatiao_schema_destinations_changed,                                       \
    (const guatiao_value *schema, const guatiao_value *submitted, const guatiao_value *stored,  \
     guatiao_str placeholder, const guatiao_alloc *alloc, guatiao_value *out),                  \
    (schema, submitted, stored, placeholder, alloc, out), "")                                   \
  X(guatiao_status, guatiao_schema_secret_places,                                              \
    (const guatiao_value *schema, const guatiao_value *value, const guatiao_alloc *alloc,      \
     guatiao_value *out),                                                                      \
    (schema, value, alloc, out), "")                                                           \
  GT_TEXT_FORMS(X, date)                                                                        \
  GT_TEXT_FORMS(X, time)                                                                        \
  GT_TEXT_FORMS(X, datetime)                                                                    \
  GT_TEXT_FORMS(X, timestamp)                                                                   \
  GT_TEXT_FORMS(X, span)                                                                        \
  X(guatiao_status, guatiao_date_add_span,                                                     \
    (const guatiao_date *date, const guatiao_span *span, guatiao_date *out), (date, span, out), "") \
  X(guatiao_status, guatiao_datetime_add_span,                                                 \
    (const guatiao_datetime *at, const guatiao_span *span, guatiao_datetime *out), (at, span, out), "") \
  X(guatiao_status, guatiao_duration_read,                                                     \
    (const guatiao_value *value, uint64_t *seconds, uint32_t *nanoseconds),                     \
    (value, seconds, nanoseconds), "")                                                          \
  X(guatiao_status, guatiao_wire_encode,                                                       \
    (const guatiao_alloc *alloc, const guatiao_value *value, guatiao_value *out), (alloc, value, out), "") \
  X(guatiao_status, guatiao_wire_decode,                                                       \
    (const guatiao_alloc *alloc, guatiao_bytes bytes, guatiao_value *out), (alloc, bytes, out), "") \
  X(guatiao_status, guatiao_wire_announce,                                                     \
    (const guatiao_alloc *alloc, uint64_t channel, const guatiao_value *schema, guatiao_value *out), \
    (alloc, channel, schema, out), "")                                                          \
  X(guatiao_status, guatiao_wire_send,                                                         \
    (const guatiao_alloc *alloc, uint64_t channel, const guatiao_value *value, guatiao_value *out), \
    (alloc, channel, value, out), "")                                                           \
  X(guatiao_status, guatiao_wire_close,                                                        \
    (const guatiao_alloc *alloc, uint64_t channel, guatiao_value *out), (alloc, channel, out), "") \
  X(guatiao_wire_receiver *, guatiao_wire_receiver_new, (const guatiao_alloc *alloc), (alloc), "") \
  X(guatiao_status, guatiao_wire_receiver_accept,                                              \
    (guatiao_wire_receiver *recv, guatiao_bytes frame, guatiao_wire_event *out_event),          \
    (recv, frame, out_event), "")                                                               \
  GT_VOID(guatiao_wire_receiver_free, (guatiao_wire_receiver *recv), (recv), "")                \
  X(guatiao_registry *, guatiao_registry_new,                                                  \
    (guatiao_str id, guatiao_str version, const guatiao_alloc *alloc), (id, version, alloc), "load") \
  GT_VOID(guatiao_registry_free, (guatiao_registry *reg), (reg), "load")                        \
  X(const guatiao_host_info *, guatiao_registry_host, (guatiao_registry *reg), (reg), "load")   \
  X(guatiao_status, guatiao_registry_keyed_by, (guatiao_registry *reg, guatiao_str t), (reg, t), "load") \
  X(guatiao_status, guatiao_registry_libraries_keyed_by, (guatiao_registry *reg, guatiao_str t), \
    (reg, t), "load")                                                                           \
  X(guatiao_status, guatiao_registry_load_file,                                                \
    (guatiao_registry *reg, guatiao_str path, const guatiao_alloc *alloc, guatiao_value *out),  \
    (reg, path, alloc, out), "load")                                                            \
  X(guatiao_status, guatiao_registry_register_entry,                                           \
    (guatiao_registry *reg, guatiao_str name,                                                   \
     const guatiao_library_info *(*entry)(const guatiao_host_info *), const guatiao_alloc *alloc, \
     guatiao_value *out),                                                                       \
    (reg, name, entry, alloc, out), "load")                                                     \
  X(guatiao_status, guatiao_registry_add_source_file,                                          \
    (guatiao_registry *reg, guatiao_str path, const guatiao_value *config, guatiao_provider_error *err), \
    (reg, path, config, err), "load")                                                           \
  X(guatiao_status, guatiao_registry_source_file_settings,                                     \
    (const guatiao_registry *reg, guatiao_str path, const guatiao_alloc *alloc, guatiao_value *out, \
     guatiao_provider_error *err),                                                              \
    (reg, path, alloc, out, err), "load")                                                       \
  X(guatiao_status, guatiao_registry_watch_dir, (guatiao_registry *reg, guatiao_str dir, guatiao_str rules), \
    (reg, dir, rules), "load")                                                                  \
  X(guatiao_status, guatiao_registry_refresh,                                                  \
    (guatiao_registry *reg, const guatiao_alloc *alloc, guatiao_value *out), (reg, alloc, out), "load") \
  X(guatiao_status, guatiao_registry_scan_dir_rules,                                           \
    (guatiao_registry *reg, guatiao_str dir, bool descending, guatiao_str rules,                \
     const guatiao_alloc *alloc, guatiao_value *out),                                           \
    (reg, dir, descending, rules, alloc, out), "load")                                          \
  X(guatiao_status, guatiao_registry_scan_path,                                                \
    (guatiao_registry *reg, guatiao_str spec, bool descending, guatiao_str rules,               \
     const guatiao_alloc *alloc, guatiao_value *out),                                           \
    (reg, spec, descending, rules, alloc, out), "load")                                         \
  X(guatiao_status, guatiao_registry_libraries,                                                \
    (const guatiao_registry *reg, const guatiao_alloc *alloc, guatiao_value *out), (reg, alloc, out), "load") \
  X(guatiao_status, guatiao_registry_providers,                                                \
    (const guatiao_registry *reg, guatiao_str kind, const guatiao_alloc *alloc, guatiao_value *out), \
    (reg, kind, alloc, out), "load")                                                            \
  X(guatiao_status, guatiao_registry_catalog,                                                  \
    (const guatiao_registry *reg, const guatiao_alloc *alloc, guatiao_value *out), (reg, alloc, out), "load") \
  X(guatiao_status, guatiao_registry_provider,                                                 \
    (const guatiao_registry *reg, guatiao_str key, const guatiao_alloc *alloc, guatiao_value *out), \
    (reg, key, alloc, out), "load")                                                             \
  X(guatiao_status, guatiao_registry_available,                                                \
    (const guatiao_registry *reg, guatiao_str kind, const guatiao_alloc *alloc, guatiao_value *out), \
    (reg, kind, alloc, out), "load")                                                            \
  X(guatiao_status, guatiao_registry_why_not,                                                  \
    (const guatiao_registry *reg, guatiao_str kind, const guatiao_alloc *alloc, guatiao_value *out), \
    (reg, kind, alloc, out), "load")                                                            \
  X(guatiao_status, guatiao_registry_best,                                                     \
    (const guatiao_registry *reg, guatiao_str kind, const guatiao_alloc *alloc, guatiao_value *out), \
    (reg, kind, alloc, out), "load")                                                            \
  X(bool, guatiao_registry_provider_available,                                                 \
    (const guatiao_registry *reg, guatiao_str key, guatiao_str *reason), (reg, key, reason), "load") \
  X(guatiao_status, guatiao_registry_set_priority, (guatiao_registry *reg, guatiao_str id, int32_t p), \
    (reg, id, p), "load")                                                                       \
  X(int32_t, guatiao_registry_priority, (const guatiao_registry *reg, guatiao_str id), (reg, id), "load") \
  X(guatiao_status, guatiao_registry_set_import_search, (guatiao_registry *reg, uint32_t search), \
    (reg, search), "load")                                                                      \
  X(uint32_t, guatiao_registry_import_search, (const guatiao_registry *reg), (reg), "load")     \
  X(guatiao_status, guatiao_registry_set_verify,                                                \
    (guatiao_registry *reg, const guatiao_verify *verify), (reg, verify), "load")               \
  X(const void *, guatiao_registry_provider_vtable,                                            \
    (const guatiao_registry *reg, guatiao_str key, size_t *size), (reg, key, size), "load")     \
  X(const void *, guatiao_registry_provider_table,                                             \
    (const guatiao_registry *reg, guatiao_str key, guatiao_str kind, size_t *size),             \
    (reg, key, kind, size), "load")                                                             \
  X(void *, guatiao_registry_provider_ctx, (const guatiao_registry *reg, guatiao_str key), (reg, key), "load") \
  X(const guatiao_value *, guatiao_registry_provider_config,                                   \
    (const guatiao_registry *reg, guatiao_str key), (reg, key), "load")                        \
  X(guatiao_status, guatiao_registry_provider_meta,                                            \
    (const guatiao_registry *reg, guatiao_str key, const guatiao_alloc *alloc, guatiao_value *out), \
    (reg, key, alloc, out), "load")                                                             \
  X(guatiao_status, guatiao_registry_provider_create,                                          \
    (const guatiao_registry *reg, guatiao_str key, const guatiao_value *config, void **out,     \
     guatiao_provider_error *err),                                                              \
    (reg, key, config, out, err), "load")                                                       \
  GT_VOID(guatiao_registry_provider_destroy,                                                    \
          (const guatiao_registry *reg, guatiao_str key, void *instance), (reg, key, instance), "load") \
  X(guatiao_status, guatiao_registry_retire, (guatiao_registry *reg, guatiao_str key), (reg, key), "load") \
  X(guatiao_status, guatiao_registry_unload, (guatiao_registry *reg, guatiao_str key), (reg, key), "load") \
  X(guatiao_status, guatiao_registry_unload_unchecked, (guatiao_registry *reg, guatiao_str key), \
    (reg, key), "load")                                                                         \
  X(guatiao_status, guatiao_registry_collect,                                                  \
    (guatiao_registry *reg, const guatiao_alloc *alloc, guatiao_value *out), (reg, alloc, out), "load")

#define GT_SERDE(X)                                                                             \
  X(guatiao_status, guatiao_json_parse_ex,                                                     \
    (guatiao_str text, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out,            \
     guatiao_parse_error *err),                                                                 \
    (text, how, alloc, out, err), "")                                                           \
  X(guatiao_status, guatiao_json_emit,                                                         \
    (const guatiao_value *v, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out),     \
    (v, how, alloc, out), "")                                                                   \
  X(guatiao_status, guatiao_json_emit_pretty,                                                  \
    (const guatiao_value *v, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out),     \
    (v, how, alloc, out), "")                                                                   \
  X(guatiao_status, guatiao_toml_parse_ex,                                                     \
    (guatiao_str text, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out,            \
     guatiao_parse_error *err),                                                                 \
    (text, how, alloc, out, err), "toml")                                                       \
  X(guatiao_status, guatiao_toml_emit,                                                         \
    (const guatiao_value *v, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out),     \
    (v, how, alloc, out), "toml")                                                               \
  X(guatiao_status, guatiao_yaml_parse_ex,                                                     \
    (guatiao_str text, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out,            \
     guatiao_parse_error *err),                                                                 \
    (text, how, alloc, out, err), "yaml")                                                       \
  X(guatiao_status, guatiao_yaml_emit,                                                         \
    (const guatiao_value *v, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out),     \
    (v, how, alloc, out), "yaml")                                                               \
  X(guatiao_status, guatiao_json_to_wire,                                                      \
    (guatiao_str text, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out,            \
     guatiao_parse_error *err),                                                                 \
    (text, how, alloc, out, err), "")                                                           \
  X(guatiao_status, guatiao_json_from_wire,                                                    \
    (guatiao_bytes bytes, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out),        \
    (bytes, how, alloc, out), "")                                                               \
  X(guatiao_status, guatiao_toml_to_wire,                                                      \
    (guatiao_str text, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out,            \
     guatiao_parse_error *err),                                                                 \
    (text, how, alloc, out, err), "toml")                                                       \
  X(guatiao_status, guatiao_toml_from_wire,                                                    \
    (guatiao_bytes bytes, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out),        \
    (bytes, how, alloc, out), "toml")                                                           \
  X(guatiao_status, guatiao_yaml_to_wire,                                                      \
    (guatiao_str text, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out,            \
     guatiao_parse_error *err),                                                                 \
    (text, how, alloc, out, err), "yaml")                                                       \
  X(guatiao_status, guatiao_yaml_from_wire,                                                    \
    (guatiao_bytes bytes, uint32_t how, const guatiao_alloc *alloc, guatiao_value *out),        \
    (bytes, how, alloc, out), "yaml")

#define GT_INTAKE(X)                                                                            \
  X(guatiao_status, guatiao_intake_check,                                                      \
    (const guatiao_value *schema, const guatiao_value *form, const guatiao_alloc *alloc,        \
     guatiao_value *out),                                                                       \
    (schema, form, alloc, out), "")                                                             \
  X(guatiao_status, guatiao_intake_layout,                                                     \
    (const guatiao_value *schema, const guatiao_value *form, const guatiao_alloc *alloc,        \
     guatiao_value *out),                                                                       \
    (schema, form, alloc, out), "")                                                             \
  X(guatiao_status, guatiao_intake_for_schema,                                                 \
    (const guatiao_value *schema, const guatiao_alloc *alloc, guatiao_value *out), (schema, alloc, out), "") \
  X(guatiao_status, guatiao_intake_provider_form,                                              \
    (const guatiao_value *schema, const guatiao_value *meta, const guatiao_alloc *alloc,        \
     guatiao_value *out),                                                                       \
    (schema, meta, alloc, out), "")                                                             \
  X(guatiao_status, guatiao_intake_form_for,                                                   \
    (const guatiao_value *form, const guatiao_value *schema, guatiao_str path,                  \
     const guatiao_alloc *alloc, guatiao_value *out),                                           \
    (form, schema, path, alloc, out), "")                                                       \
  X(guatiao_status, guatiao_intake_is_visible,                                                 \
    (const guatiao_value *schema, const guatiao_value *form, guatiao_str key,                   \
     const guatiao_value *values, bool *out),                                                   \
    (schema, form, key, values, out), "")                                                       \
  X(const guatiao_value *, guatiao_intake_path_get, (const guatiao_value *value, guatiao_str path), \
    (value, path), "")                                                                          \
  X(const guatiao_value *, guatiao_intake_resolve, (const guatiao_value *schema, guatiao_str key), \
    (schema, key), "")                                                                          \
  X(guatiao_status, guatiao_intake_flat_keys,                                                  \
    (const guatiao_value *schema, guatiao_str key, const guatiao_alloc *alloc, guatiao_value *out), \
    (schema, key, alloc, out), "")                                                              \
  X(guatiao_status, guatiao_intake_flatten,                                                    \
    (const guatiao_value *schema, guatiao_str key, const guatiao_value *value,                  \
     const guatiao_alloc *alloc, guatiao_value *out),                                           \
    (schema, key, value, alloc, out), "")                                                       \
  X(guatiao_status, guatiao_intake_unflatten,                                                  \
    (const guatiao_value *schema, guatiao_str key, const guatiao_value *store,                  \
     const guatiao_alloc *alloc, guatiao_value *out),                                           \
    (schema, key, store, alloc, out), "")

/* One table of pointers per library, a field per export. */
#define GT_FIELD(ret, name, params, args, feature) ret(*name) params;
#define GT_VOID_FIELD(name, params, args, feature) void(*name) params;

#define X GT_FIELD
#define GT_VOID GT_VOID_FIELD
typedef struct gt_core_fns {
  GT_CORE(X)
} gt_core_fns;
typedef struct gt_serde_fns {
  GT_SERDE(X)
} gt_serde_fns;
typedef struct gt_intake_fns {
  GT_INTAKE(X)
} gt_intake_fns;
#undef X
#undef GT_VOID

extern gt_core_fns gt_core;
extern gt_serde_fns gt_serde;
extern gt_intake_fns gt_intake;

enum { GT_LIB_CORE = 0, GT_LIB_SERDE = 1, GT_LIB_INTAKE = 2 };

/*
 * Opens the library at `path` (UTF-8) as `lib` and resolves its exports.
 * Answers 0, or 1 when the file did not open (its reason in `err`), or 2
 * when an export every build has is missing (its name in `err`). A
 * library opened stays open for the process: trees it built record its
 * allocator, whose code lives in its image.
 */
int gt_open(int lib, const char *path, char *err, size_t errlen);

/* 1 when the file at `path` opens and exports `symbol`; it is closed again. */
int gt_file_carries(const char *path, const char *symbol);

/* Whether `lib` is open. */
int gt_is_open(int lib);

/* The feature an absent optional export of `lib` needs, or NULL when the
 * export is present or unknown. */
const char *gt_missing_feature(int lib, const char *name);

/* A function pointer from an image already open (`lib`), or NULL. */
void *gt_symbol_of(int lib, const char *name);

/* ---- allocators ---------------------------------------------------------- */

/* The binding's allocator, over the C library's malloc: every tree the
 * gateway builds without being told otherwise. It lives in its image,
 * which stays loaded for the process. */
extern const guatiao_alloc gt_binding_alloc;

/* The core's wiping allocator, filled once when the core opens (on the
 * interpreter's thread), so a library's thread reads it without a lock. */
extern guatiao_alloc gt_wiping_alloc_buf;

/* Diagnostics the tests read: bytes copied into an array by a reveal, and
 * bytes of call scratch overwritten before release. */
extern size_t gt_stat_reveal_copied;
extern size_t gt_stat_scratch_wiped;

/* An allocator that counts the blocks it handed out and has not had back. */
typedef struct gt_counting {
  guatiao_alloc alloc;
  int64_t live;
  int64_t total;
  int64_t zeroed; /* blocks given back holding only zero bytes: what a wipe leaves */
  int refusing; /* set, every allocation is refused: a caller's failure paths */
} gt_counting;
gt_counting *gt_counting_new(void);
int64_t gt_counting_live(const gt_counting *c);
int64_t gt_counting_zeroed(const gt_counting *c);

/* An environment variable as UTF-8 into `buf`; 1 when it is set and fits. */
int gt_getenv(const char *name, char *buf, size_t n);

/* malloc through the binding's allocator, for text written into an error
 * from any thread. */
void *gt_malloc(size_t n);

/* ---- the interpreter's thread ------------------------------------------- */

void gt_note_main_thread(void);
int gt_on_main_thread(void);

/* A lock for the few structures any thread may touch. */
void gt_lock(void);
void gt_unlock(void);

#endif
