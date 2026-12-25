! This Source Code Form is subject to the terms of the Mozilla Public
! License, v. 2.0. If a copy of the MPL was not distributed with this
! file, You can obtain one at https://mozilla.org/MPL/2.0/.

!> Fortran bindings over the guatiao C ABI: `use guatiao`.
!>
!> Values, statuses, schemas and configurations, values on the wire and
!> channels, the registry, kinds and providers. Documents (guatiao_serde),
!> forms (guatiao_intake) and dates and times (guatiao_civil) are modules
!> of their own.
module guatiao
  use guatiao_c, only: GUATIAO_TAG_ABSENT, GUATIAO_TAG_NULL, GUATIAO_TAG_BOOL, GUATIAO_TAG_NUMBER, &
                       GUATIAO_TAG_STRING, GUATIAO_TAG_BYTES, GUATIAO_TAG_LIST, GUATIAO_TAG_MAP, &
                       GUATIAO_ABI_VERSION, GUATIAO_ALLOC_WIPES, GUATIAO_MAX_DEPTH, GUATIAO_C_TRUE, GUATIAO_C_FALSE, &
                       GUATIAO_IMPORT_SEARCH_LIBRARY, GUATIAO_IMPORT_SEARCH_PATH, &
                       GUATIAO_ROLE_LIBRARY, GUATIAO_ROLE_SOURCE, GUATIAO_ROLE_IMPORT, GUATIAO_ROLE_FILE, &
                       GUATIAO_PLACEMENT_HELD, GUATIAO_PLACEMENT_COPY, GUATIAO_VERIFY_ALLOW_SHARED_COPY_DIR, &
                       GUATIAO_VERIFY_ALLOW_UNHELD, GUATIAO_VERIFY_ALLOW_COPY_BY_PATH, &
                       GUATIAO_VERIFY_ALLOW_CHANGED_DECLARATION
  use guatiao_errors
  use guatiao_native, only: guatiao_use_library, guatiao_library_path, guatiao_allocator, &
                            guatiao_default_allocator, guatiao_wiping_alloc, GUATIAO_LIB_CORE => GT_CORE, &
                            GUATIAO_LIB_SERDE => GT_SERDE, GUATIAO_LIB_INTAKE => GT_INTAKE
  use guatiao_values, only: guatiao_value, guatiao_text, guatiao_map, guatiao_list, guatiao_null, &
                            guatiao_absent, guatiao_of, guatiao_number, guatiao_value_from_raw
  use guatiao_schema
  use guatiao_host, only: guatiao_registry, guatiao_instance, guatiao_open_registry, guatiao_checked_file, &
                          guatiao_check_fn, guatiao_verify_live
  use guatiao_kinds, only: guatiao_impl, guatiao_kind, guatiao_serving, guatiao_remote, guatiao_bind, &
                           guatiao_bind_instance, guatiao_bind_table, guatiao_live_objects, guatiao_generation_word
  use guatiao_provide, only: guatiao_library, guatiao_new_library, guatiao_register_library, guatiao_build_i
  use guatiao_wire
  implicit none
  public
end module guatiao
