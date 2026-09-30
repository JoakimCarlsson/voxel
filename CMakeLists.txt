cmake_minimum_required(VERSION 3.25)

project(voxel VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

set(FETCHCONTENT_BASE_DIR "${CMAKE_SOURCE_DIR}/.fetchcontent-cache" CACHE PATH
    "Shared FetchContent dependency cache")

enable_testing()

add_subdirectory(engine)
add_subdirectory(authoring)
add_subdirectory(editor)
add_subdirectory(cli)
add_subdirectory(benchmark)
