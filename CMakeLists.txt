cmake_minimum_required(VERSION 3.25)

project(voxel VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

set(FETCHCONTENT_BASE_DIR "${CMAKE_SOURCE_DIR}/.fetchcontent-cache" CACHE PATH
    "Shared FetchContent dependency cache")

enable_testing()

add_subdirectory(cpp/engine)
add_subdirectory(cpp/authoring)
add_subdirectory(cpp/editor)
add_subdirectory(cpp/cli)
