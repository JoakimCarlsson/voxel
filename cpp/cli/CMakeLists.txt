cmake_minimum_required(VERSION 3.25)

project(voxel_cli VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

option(VOXEL_CLI_BUILD_TESTS "Build the headless CLI tests" ON)

enable_testing()

if(NOT TARGET voxel::authoring)
    if(NOT DEFINED FETCHCONTENT_BASE_DIR)
        get_filename_component(VOXEL_FETCHCONTENT_CACHE
            "${CMAKE_CURRENT_SOURCE_DIR}/../../.fetchcontent-cache" ABSOLUTE)
        set(FETCHCONTENT_BASE_DIR "${VOXEL_FETCHCONTENT_CACHE}"
            CACHE PATH "Shared FetchContent dependency cache")
    endif()
    add_subdirectory("${CMAKE_CURRENT_SOURCE_DIR}/../authoring"
                     "${CMAKE_CURRENT_BINARY_DIR}/authoring")
endif()

add_library(voxel_cli_lib STATIC
    src/command/address.cpp
    src/command/context.cpp
    src/command/dispatch.cpp
    src/command/help.cpp
    src/command/table.cpp
    src/command/workspace.cpp
    src/ops/animation.cpp
    src/ops/particles.cpp
    src/ops/apply.cpp
    src/ops/asset.cpp
    src/ops/asset_edit.cpp
    src/ops/component.cpp
    src/ops/component_edit.cpp
    src/ops/describe.cpp
    src/ops/diagnostics.cpp
    src/ops/diff.cpp
    src/ops/entity.cpp
    src/ops/launch.cpp
    src/ops/lock.cpp
    src/ops/prefab.cpp
    src/ops/process.cpp
    src/ops/profile.cpp
    src/ops/project.cpp
    src/ops/project_edit.cpp
    src/ops/revision.cpp
    src/ops/scene.cpp
    src/ops/session_ops.cpp
    src/ops/settings.cpp
    src/ops/validate.cpp
    src/output/result.cpp
    src/output/writer.cpp
    src/session/attach.cpp
)
add_library(voxel::cli_lib ALIAS voxel_cli_lib)
target_include_directories(voxel_cli_lib PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}/src")
target_link_libraries(voxel_cli_lib PUBLIC voxel::authoring)
target_compile_features(voxel_cli_lib PUBLIC cxx_std_23)
target_compile_definitions(voxel_cli_lib PUBLIC
    VOXEL_CLI_VERSION="${PROJECT_VERSION}")
set_target_properties(voxel_cli_lib PROPERTIES CXX_EXTENSIONS OFF)
if(COMMAND voxel_enable_clang_tidy)
    voxel_enable_clang_tidy(voxel_cli_lib)
endif()

add_executable(voxel src/main.cpp)
target_link_libraries(voxel PRIVATE voxel::cli_lib)
target_compile_features(voxel PRIVATE cxx_std_23)
set_target_properties(voxel PROPERTIES CXX_EXTENSIONS OFF)
if(COMMAND voxel_enable_clang_tidy)
    voxel_enable_clang_tidy(voxel)
endif()

foreach(target voxel_cli_lib voxel)
    if(MSVC)
        target_compile_options(${target} PRIVATE /W4 /permissive-)
    elseif(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
        target_compile_options(${target} PRIVATE -Wall -Wextra -Wpedantic)
    endif()
endforeach()

if(VOXEL_CLI_BUILD_TESTS)
    add_executable(voxel_cli_tests
        tests/test_main.cpp
        tests/test_value.cpp
        tests/test_address.cpp
        tests/test_help.cpp
        tests/test_read_only.cpp
        tests/test_behavior.cpp
        tests/test_mutations.cpp
        tests/test_batch.cpp
        tests/test_prefabs.cpp
        tests/test_diff.cpp
        tests/test_attach.cpp
        tests/test_audio.cpp
        tests/test_animation.cpp
        tests/test_particles.cpp
    )
    target_include_directories(voxel_cli_tests PRIVATE
        "${CMAKE_CURRENT_SOURCE_DIR}")
    target_link_libraries(voxel_cli_tests PRIVATE voxel::cli_lib)
    target_compile_features(voxel_cli_tests PRIVATE cxx_std_23)
    set_target_properties(voxel_cli_tests PROPERTIES CXX_EXTENSIONS OFF)
    if(COMMAND voxel_enable_clang_tidy)
        voxel_enable_clang_tidy(voxel_cli_tests)
    endif()
    if(MSVC)
        target_compile_options(voxel_cli_tests PRIVATE /W4 /permissive-)
    elseif(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
        target_compile_options(voxel_cli_tests PRIVATE -Wall -Wextra -Wpedantic)
    endif()
    add_test(NAME voxel_cli_tests COMMAND voxel_cli_tests)
endif()
