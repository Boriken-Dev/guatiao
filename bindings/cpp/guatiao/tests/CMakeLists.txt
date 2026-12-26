# This Source Code Form is subject to the terms of the Mozilla Public
# License, v. 2.0. If a copy of the MPL was not distributed with this
# file, You can obtain one at https://mozilla.org/MPL/2.0/.

include("${CMAKE_CURRENT_SOURCE_DIR}/../cmake/GuatiaoTests.cmake")

guatiao_cpp_test(cpp_values SOURCES test_values.cpp LIBS guatiao::guatiao BOTH_EXCEPTION_MODES)
guatiao_cpp_test(cpp_sensitive SOURCES test_sensitive.cpp LIBS guatiao::guatiao BOTH_EXCEPTION_MODES)
guatiao_cpp_test(cpp_vectors SOURCES test_vectors.cpp LIBS guatiao::guatiao BOTH_EXCEPTION_MODES)
guatiao_cpp_test(cpp_frees SOURCES test_frees.cpp LIBS guatiao::guatiao BOTH_EXCEPTION_MODES)
guatiao_cpp_test(cpp_borrowed_list SOURCES test_borrowed_list.cpp LIBS guatiao::guatiao BOTH_EXCEPTION_MODES)
guatiao_cpp_test(cpp_borrowed_value SOURCES test_borrowed_value.cpp LIBS guatiao::guatiao BOTH_EXCEPTION_MODES)
# The library of four providers a settings screen lists, written in C: the
# catalog test copies this file to a directory of its own and scans it.
enable_language(C)
add_library(catalog_library SHARED "${GUATIAO_REPO}/crates/guatiao/tests/c_consumer/catalog_library.c")
target_include_directories(catalog_library PRIVATE "${GUATIAO_REPO}/crates/guatiao/include"
                           "${GUATIAO_REPO}/examples/greeter_kind/include")
set_target_properties(catalog_library PROPERTIES C_STANDARD 11)
if(WIN32)
  set_target_properties(catalog_library PROPERTIES PREFIX "")
endif()
guatiao_cpp_test(cpp_catalog SOURCES test_catalog.cpp LIBS guatiao::guatiao ${CMAKE_DL_LIBS} BOTH_EXCEPTION_MODES
                 DEFINITIONS "GUATIAO_CATALOG_LIBRARY=\"$<TARGET_FILE:catalog_library>\"")
add_dependencies(cpp_catalog catalog_library)
add_dependencies(cpp_catalog_noexcept catalog_library)
# A source written in C that declares its settings, and a library that is
# no source: the settings test reads the first and is refused by the second.
add_library(settings_source SHARED "${GUATIAO_REPO}/crates/guatiao/tests/c_consumer/source_in_c.c")
target_include_directories(settings_source PRIVATE "${GUATIAO_REPO}/crates/guatiao/include"
                           "${GUATIAO_REPO}/examples/greeter_kind/include")
set_target_properties(settings_source PROPERTIES C_STANDARD 11)
if(WIN32)
  set_target_properties(settings_source PROPERTIES PREFIX "")
endif()
guatiao_cpp_test(cpp_settings SOURCES test_settings.cpp LIBS guatiao::guatiao BOTH_EXCEPTION_MODES
                 DEFINITIONS "GUATIAO_SETTINGS_SOURCE=\"$<TARGET_FILE:settings_source>\""
                             "GUATIAO_SETTINGS_NOT_A_SOURCE=\"$<TARGET_FILE:catalog_library>\"")
add_dependencies(cpp_settings settings_source catalog_library)
add_dependencies(cpp_settings_noexcept settings_source catalog_library)
guatiao_cpp_test(cpp_throwing SOURCES test_throwing.cpp LIBS guatiao::guatiao
                 INCLUDES "${GUATIAO_REPO}/examples/greeter_kind/include" "${GUATIAO_REPO}/examples/greeter_kind/cpp")
guatiao_cpp_test(cpp_kinds SOURCES test_kinds.cpp LIBS guatiao::guatiao Threads::Threads BOTH_EXCEPTION_MODES
                 INCLUDES "${GUATIAO_REPO}/examples/greeter_kind/include" "${GUATIAO_REPO}/examples/greeter_kind/cpp")
set(kinds_include "${GUATIAO_REPO}/examples/greeter_kind/include" "${GUATIAO_REPO}/examples/greeter_kind/cpp")
# A kind that grew: a host and a provider at each generation, over the
# Rust shelf libraries and Rust's caller of a shelf (the workspace's build).
foreach(generation grown born)
  if(generation STREQUAL "grown")
    set(shelf_dir "${GUATIAO_REPO}/examples/shelf_kind")
    set(grown 1)
  else()
    set(shelf_dir "${GUATIAO_REPO}/examples/shelf_kind/born")
    set(grown 0)
  endif()
  guatiao_cpp_test(cpp_generations_${generation} SOURCES test_generations.cpp LIBS guatiao::guatiao ${CMAKE_DL_LIBS}
                   BOTH_EXCEPTION_MODES INCLUDES "${shelf_dir}/include" "${shelf_dir}/cpp"
                   DEFINITIONS "GT_GROWN=${grown}" "SHELF_DIR=\"${guatiao_native_core_DIRECTORY}\""
                               "GUATIAO_SHARED_PREFIX=\"${CMAKE_SHARED_LIBRARY_PREFIX}\""
                               "GUATIAO_SHARED_SUFFIX=\"${CMAKE_SHARED_LIBRARY_SUFFIX}\"")
endforeach()
set(shelf_include "${GUATIAO_REPO}/examples/shelf_kind/include" "${GUATIAO_REPO}/examples/shelf_kind/cpp")
guatiao_cpp_compile_fail(cpp_refuses_a_later_slot_required compile_fail/later_slot_required.cpp
                         "a slot added after a kind was born may be absent, so it is optional"
                         LIBS guatiao::guatiao INCLUDES ${shelf_include})
guatiao_cpp_compile_fail(cpp_refuses_a_generation_left_out compile_fail/generation_left_out.cpp
                         "generations are numbered from 1 with none left out"
                         LIBS guatiao::guatiao INCLUDES ${shelf_include})
guatiao_cpp_compile_fail(cpp_refuses_an_earlier_generation_after_a_later_one compile_fail/earlier_after_later.cpp
                         "a generation's slots come after every earlier generation's"
                         LIBS guatiao::guatiao INCLUDES ${shelf_include})
guatiao_cpp_compile_fail(cpp_refuses_a_since_of_0 compile_fail/since_0.cpp
                         "since is 0" LIBS guatiao::guatiao INCLUDES ${shelf_include})
guatiao_cpp_compile_fail(cpp_refuses_a_word_with_no_slots compile_fail/word_without_slots.cpp
                         "each generation's word is followed by the slots it added"
                         LIBS guatiao::guatiao INCLUDES ${shelf_include})
guatiao_cpp_compile_fail(cpp_refuses_a_misdeclared_method compile_fail/misdeclared_method.cpp
                         "does not fit its slot" LIBS guatiao::guatiao INCLUDES ${kinds_include})
guatiao_cpp_compile_fail(cpp_refuses_a_missing_required_slot compile_fail/missing_required.cpp
                         "is a required slot" LIBS guatiao::guatiao INCLUDES ${kinds_include})
guatiao_cpp_compile_fail(cpp_refuses_a_kind_against_its_table compile_fail/kind_against_its_table.cpp
                         "does not stand for its field" LIBS guatiao::guatiao INCLUDES ${kinds_include})
guatiao_cpp_compile_fail(cpp_refuses_a_view_of_a_temporary compile_fail/temporary_as_map.cpp
                         "would dangle" LIBS guatiao::guatiao)
guatiao_cpp_compile_fail(cpp_refuses_a_pointer_as_an_item compile_fail/pointer_item.cpp
                         "deleted" LIBS guatiao::guatiao)
guatiao_cpp_compile_fail(cpp_refuses_an_argument_the_slot_does_not_take compile_fail/pointer_argument.cpp
                         "not one the slot takes" LIBS guatiao::guatiao INCLUDES ${kinds_include})
guatiao_cpp_compile_fail(cpp_refuses_copying_a_revealed_span compile_fail/revealed_copy.cpp
                         "deleted" LIBS guatiao::guatiao)
guatiao_cpp_compile_fail(cpp_refuses_returning_a_revealed_span compile_fail/revealed_returned.cpp
                         "deleted" LIBS guatiao::guatiao)
guatiao_cpp_compile_fail(cpp_refuses_returning_a_view_of_a_revealed_span compile_fail/revealed_view_escapes.cpp
                         "points into the span" LIBS guatiao::guatiao)
guatiao_cpp_compile_fail(cpp_refuses_making_a_revealed_span compile_fail/revealed_made.cpp
                         "private" LIBS guatiao::guatiao)
guatiao_cpp_test(cpp_number_text SOURCES test_number_text.cpp LIBS guatiao::guatiao BOTH_EXCEPTION_MODES
                 DEFINITIONS GUATIAO_CPP_NO_FLOAT_CHARCONV)
guatiao_check_kinds(cpp_kinds_agree_with_their_description
                    HEADER "${GUATIAO_REPO}/examples/greeter_kind/cpp/greeter_kind.hpp"
                    DESCRIPTION "${GUATIAO_REPO}/examples/greeter_kind/include/greeter_kind.kinds.json")
guatiao_check_kinds(cpp_kind_check_refuses_a_lent_tree_declared_taken
                    HEADER "${CMAKE_CURRENT_SOURCE_DIR}/kind_check/lent_declared_taken.hpp"
                    DESCRIPTION "${GUATIAO_REPO}/examples/greeter_kind/include/greeter_kind.kinds.json"
                    EXPECT "greeter.check: declared bool\\(map\\), described bool\\(map_ref\\)")
guatiao_check_kinds(cpp_kind_check_reads_a_named_kind_past_a_comment
                    HEADER kind_check/named_after_a_comment.hpp
                    DESCRIPTION "${GUATIAO_REPO}/examples/greeter_kind/include/greeter_kind.kinds.json"
                    EXPECT "tally.count: declared void\\(\\), described int64_t\\(\\)")
guatiao_check_kinds(cpp_kind_check_reads_a_nullable_value
                    HEADER kind_check/keeper_kind.hpp
                    DESCRIPTION "${GUATIAO_REPO}/examples/keeper_library/keeper.kinds.json")
guatiao_check_kinds(cpp_kind_check_refuses_a_nullable_value_declared_a_view
                    HEADER kind_check/keeper_not_nullable.hpp
                    DESCRIPTION "${GUATIAO_REPO}/examples/keeper_library/keeper.kinds.json"
                    EXPECT "keeper.keep_if: declared string\\(view\\), described string\\(nullable_view\\)")
guatiao_check_kinds(cpp_sensitive_kinds_agree_with_their_description
                    HEADER kind_check/vault_kind.hpp
                    DESCRIPTION kind_check/vault.kinds.json)
guatiao_check_kinds(cpp_kind_check_refuses_missing_sensitive
                    HEADER kind_check/missing_sensitive.hpp
                    DESCRIPTION kind_check/vault.kinds.json
                    EXPECT "vault.pin: described sensitive, declared required")
guatiao_check_kinds(cpp_kind_check_refuses_a_kind_lending_records
                    HEADER kind_check/records_kind.hpp
                    DESCRIPTION kind_check/records.kinds.json
                    EXPECT "run: the kind run is not declared in C\\+\\+: slot `pull` takes records \\(`Unit`\\), which only Rust and C carry")
guatiao_check_kinds(cpp_kind_check_refuses_a_kind_opening_one_lending_records
                    HEADER kind_check/records_kind.hpp
                    DESCRIPTION kind_check/records.kinds.json
                    EXPECT "converter: the kind converter is not declared in C\\+\\+: `converter` opens a `run`: slot `pull` takes records \\(`Unit`\\), which only Rust and C carry")
guatiao_check_kinds(cpp_kind_check_refuses_extra_sensitive
                    HEADER kind_check/extra_sensitive.hpp
                    DESCRIPTION kind_check/vault.kinds.json
                    EXPECT "vault.label: declared sensitive, not described sensitive")

guatiao_check_kinds(cpp_grown_kinds_agree_with_their_description
                    HEADER "${GUATIAO_REPO}/examples/shelf_kind/cpp/shelf_kind.hpp"
                    DESCRIPTION "${GUATIAO_REPO}/examples/shelf_kind/include/shelf_kind.kinds.json")
guatiao_check_kinds(cpp_born_kinds_agree_with_their_description
                    HEADER "${GUATIAO_REPO}/examples/shelf_kind/born/cpp/shelf_kind.hpp"
                    DESCRIPTION "${GUATIAO_REPO}/examples/shelf_kind/born/include/shelf_kind.kinds.json")
guatiao_check_kinds(cpp_kind_check_refuses_a_kind_declared_before_it_grew
                    HEADER "${GUATIAO_REPO}/examples/shelf_kind/born/cpp/shelf_kind.hpp"
                    DESCRIPTION "${GUATIAO_REPO}/examples/shelf_kind/include/shelf_kind.kinds.json"
                    EXPECT "shelf: described with 1 generations after the first, declared with 0 words")
add_test(NAME cpp_kind_check_reads_the_vectors_of_kinds_that_grew
         COMMAND "${CMAKE_COMMAND}" "-DVECTORS=${GUATIAO_REPO}/crates/guatiao-derive/tests/vectors/floor_hash.json"
                 "-DCHECK=${GUATIAO_REPO}/bindings/cpp/guatiao/cmake/GuatiaoKindCheck.cmake"
                 "-DHEADER=${CMAKE_CURRENT_SOURCE_DIR}/kind_check/vector_kinds.hpp"
                 "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/generation_vectors"
                 -P "${CMAKE_CURRENT_SOURCE_DIR}/kind_check/generation_vectors.cmake")

# Verified loading: the C greeter, and a marker library built twice (the
# one checked and the one swapped in over it), each initialiser appending
# its id to one marker file the test reads.
add_library(verify_c_greeter SHARED "${GUATIAO_REPO}/crates/guatiao/tests/c_consumer/greeter_in_c.c")
target_include_directories(verify_c_greeter PRIVATE "${GUATIAO_REPO}/crates/guatiao/include"
                           "${GUATIAO_REPO}/examples/greeter_kind/include")
set_target_properties(verify_c_greeter PROPERTIES C_STANDARD 11)
set(verify_marker "${CMAKE_CURRENT_BINARY_DIR}/verify_marker.txt")
foreach(id verified_checked verified_swapped)
  add_library(${id} SHARED "${GUATIAO_REPO}/crates/guatiao/tests/c_consumer/ctor_marker.c")
  target_include_directories(${id} PRIVATE "${GUATIAO_REPO}/crates/guatiao/include")
  target_compile_definitions(${id} PRIVATE "MARKER_FILE=\"${verify_marker}\"" "MARKER_ID=\"${id}\"")
  set_target_properties(${id} PROPERTIES C_STANDARD 11)
  if(WIN32)
    set_target_properties(${id} PROPERTIES PREFIX "")
  endif()
endforeach()
if(WIN32)
  set_target_properties(verify_c_greeter PROPERTIES PREFIX "")
endif()
guatiao_cpp_test(cpp_verify SOURCES test_verify.cpp LIBS guatiao::guatiao BOTH_EXCEPTION_MODES
                 DEFINITIONS "GUATIAO_VERIFY_GREETER=\"$<TARGET_FILE:verify_c_greeter>\""
                             "GUATIAO_VERIFY_CHECKED=\"$<TARGET_FILE:verified_checked>\""
                             "GUATIAO_VERIFY_SWAPPED=\"$<TARGET_FILE:verified_swapped>\""
                             "GUATIAO_VERIFY_MARKER=\"${verify_marker}\""
                             "GUATIAO_SHARED_PREFIX=\"${CMAKE_SHARED_LIBRARY_PREFIX}\""
                             "GUATIAO_SHARED_SUFFIX=\"${CMAKE_SHARED_LIBRARY_SUFFIX}\"")
foreach(t cpp_verify cpp_verify_noexcept)
  add_dependencies(${t} verify_c_greeter verified_checked verified_swapped)
endforeach()
set_tests_properties(cpp_verify cpp_verify_noexcept PROPERTIES RUN_SERIAL TRUE)
