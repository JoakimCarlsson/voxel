cmake_minimum_required(VERSION 3.25)

project(voxel_benchmark VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

if(NOT TARGET voxel::engine)
    if(NOT DEFINED FETCHCONTENT_BASE_DIR)
        get_filename_component(VOXEL_FETCHCONTENT_CACHE
            "${CMAKE_CURRENT_SOURCE_DIR}/../.fetchcontent-cache" ABSOLUTE)
        set(FETCHCONTENT_BASE_DIR "${VOXEL_FETCHCONTENT_CACHE}"
            CACHE PATH "Shared FetchContent dependency cache")
    endif()
    add_subdirectory("${CMAKE_CURRENT_SOURCE_DIR}/../engine"
                     "${CMAKE_CURRENT_BINARY_DIR}/engine")
endif()

add_executable(voxel_benchmark
    src/main.cpp
    src/analysis.cpp
    src/arguments.cpp
    src/benchmark_app.cpp
    src/comparison.cpp
    src/json_reader.cpp
    src/launcher_screen.cpp
    src/metadata.cpp
    src/report.cpp
    src/results_screen.cpp
    src/scenes.cpp
    src/scoring.cpp
    src/settings.cpp
    src/suite_report.cpp
    src/sweep.cpp
    src/terrain.cpp
    src/scenario.cpp
    src/scenarios/atmosphere.cpp
    src/scenarios/barrage.cpp
    src/scenarios/bullets.cpp
    src/scenarios/churn.cpp
    src/scenarios/city.cpp
    src/scenarios/clouds.cpp
    src/scenarios/crate_field.cpp
    src/scenarios/demolition.cpp
    src/scenarios/district.cpp
    src/scenarios/lights.cpp
    src/scenarios/smoke.cpp
    src/scenarios/staging.cpp
    src/scenarios/terrain.cpp
    src/scenarios/weather.cpp
)
target_include_directories(voxel_benchmark PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}/src")
target_link_libraries(voxel_benchmark PRIVATE voxel::engine)
target_compile_features(voxel_benchmark PRIVATE cxx_std_23)
set_target_properties(voxel_benchmark PROPERTIES CXX_EXTENSIONS OFF)
if(COMMAND voxel_enable_clang_tidy)
    voxel_enable_clang_tidy(voxel_benchmark)
endif()

if(MSVC)
    target_compile_options(voxel_benchmark PRIVATE /W4 /permissive-)
elseif(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
    target_compile_options(voxel_benchmark PRIVATE -Wall -Wextra -Wpedantic)
endif()

separate_arguments(VOXEL_BENCHMARK_ARGUMENT_LIST UNIX_COMMAND
    "${VOXEL_BENCHMARK_ARGUMENTS}")
add_custom_target(run_benchmark
    COMMAND $<TARGET_FILE:voxel_benchmark> ${VOXEL_BENCHMARK_ARGUMENT_LIST}
    DEPENDS voxel_benchmark
    WORKING_DIRECTORY "${CMAKE_BINARY_DIR}"
    COMMAND_EXPAND_LISTS
    USES_TERMINAL)
