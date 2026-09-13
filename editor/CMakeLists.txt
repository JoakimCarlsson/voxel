cmake_minimum_required(VERSION 3.25)

project(voxel_editor VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

option(VOXEL_EDITOR_BUILD_TESTS "Build the headless editor tests" ON)

if(NOT TARGET voxel::engine)
    if(NOT DEFINED FETCHCONTENT_BASE_DIR)
        set(FETCHCONTENT_BASE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../.fetchcontent-cache"
            CACHE PATH "Shared FetchContent dependency cache")
    endif()
    add_subdirectory("${CMAKE_CURRENT_SOURCE_DIR}/../engine"
                     "${CMAKE_CURRENT_BINARY_DIR}/engine")
endif()

if(NOT VOXEL_ENABLE_IMGUI)
    message(FATAL_ERROR
        "The editor needs the engine Dear ImGui context: configure the engine with VOXEL_ENABLE_IMGUI=ON")
endif()

add_library(voxel_editor_lib STATIC
    src/app/actions.cpp
    src/app/asset_watch.cpp
    src/app/console_log.cpp
    src/app/editor_app.cpp
    src/app/layout.cpp
    src/app/panel_registry.cpp
    src/app/settings.cpp
    src/app/shortcuts.cpp
    src/app/subsystem.cpp
    src/app/theme.cpp
    src/document/command.cpp
    src/document/document.cpp
    src/document/document_list.cpp
    src/document/history.cpp
    src/document/prefab_edit.cpp
    src/document/selection.cpp
    src/panels/assets_panel.cpp
    src/panels/console_panel.cpp
    src/panels/hierarchy_panel.cpp
    src/panels/inspector_panel.cpp
    src/panels/property_table.cpp
    src/panels/search.cpp
    src/preview/editor_camera.cpp
    src/preview/node_index.cpp
    src/preview/preview.cpp
    src/run/game_launcher.cpp
    src/run/project_builder.cpp
    src/subsystems/camera/camera_inspector.cpp
    src/subsystems/light/light_inspector.cpp
    src/subsystems/voxel/voxel_inspector.cpp
    src/viewport/gizmo_draw.cpp
    src/viewport/picking.cpp
    src/viewport/transform_gizmo.cpp
    src/viewport/viewport.cpp
)
add_library(voxel::editor_lib ALIAS voxel_editor_lib)
target_include_directories(voxel_editor_lib PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}/src")
target_link_libraries(voxel_editor_lib PUBLIC voxel::engine)
target_compile_features(voxel_editor_lib PUBLIC cxx_std_23)
set_target_properties(voxel_editor_lib PROPERTIES CXX_EXTENSIONS OFF)
if(COMMAND voxel_enable_clang_tidy)
    voxel_enable_clang_tidy(voxel_editor_lib)
endif()

add_executable(voxel_editor src/main.cpp)
target_link_libraries(voxel_editor PRIVATE voxel::editor_lib)
target_compile_features(voxel_editor PRIVATE cxx_std_23)
set_target_properties(voxel_editor PROPERTIES CXX_EXTENSIONS OFF)
if(COMMAND voxel_enable_clang_tidy)
    voxel_enable_clang_tidy(voxel_editor)
endif()

foreach(target voxel_editor_lib voxel_editor)
    if(MSVC)
        target_compile_options(${target} PRIVATE /W4 /permissive-)
    elseif(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
        target_compile_options(${target} PRIVATE -Wall -Wextra -Wpedantic)
    endif()
endforeach()

if(APPLE AND Vulkan_LIBRARY)
    get_filename_component(VOXEL_VULKAN_LIBRARY_DIR "${Vulkan_LIBRARY}" DIRECTORY)
    set(VOXEL_EDITOR_LAUNCHER ${CMAKE_COMMAND} -E env
        "DYLD_LIBRARY_PATH=${VOXEL_VULKAN_LIBRARY_DIR}")
endif()

add_custom_target(run_editor
    COMMAND ${VOXEL_EDITOR_LAUNCHER} $<TARGET_FILE:voxel_editor>
    DEPENDS voxel_editor
    WORKING_DIRECTORY $<TARGET_FILE_DIR:voxel_editor>
    USES_TERMINAL
)

if(VOXEL_EDITOR_BUILD_TESTS)
    enable_testing()
    add_executable(voxel_editor_tests
        tests/test_main.cpp
        tests/test_prefab_edit.cpp
        tests/test_node_clipboard.cpp
        tests/test_history.cpp
        tests/test_selection.cpp
        tests/test_document.cpp
        tests/test_document_list.cpp
        tests/test_node_index.cpp
        tests/test_picking.cpp
        tests/test_editor_camera.cpp
        tests/test_search.cpp
        tests/test_settings.cpp
        tests/test_console_log.cpp
        tests/test_launcher_arguments.cpp
    )
    target_include_directories(voxel_editor_tests PRIVATE
        "${CMAKE_CURRENT_SOURCE_DIR}")
    target_link_libraries(voxel_editor_tests PRIVATE voxel::editor_lib)
    target_compile_features(voxel_editor_tests PRIVATE cxx_std_23)
    set_target_properties(voxel_editor_tests PROPERTIES CXX_EXTENSIONS OFF)
    if(COMMAND voxel_enable_clang_tidy)
        voxel_enable_clang_tidy(voxel_editor_tests)
    endif()
    if(MSVC)
        target_compile_options(voxel_editor_tests PRIVATE /W4 /permissive-)
    elseif(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
        target_compile_options(voxel_editor_tests PRIVATE -Wall -Wextra -Wpedantic)
    endif()
    add_test(NAME voxel_editor_tests COMMAND voxel_editor_tests)
endif()
