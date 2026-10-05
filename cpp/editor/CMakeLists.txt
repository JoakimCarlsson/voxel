cmake_minimum_required(VERSION 3.25)

project(voxel_editor VERSION 0.1.0 LANGUAGES C CXX)

set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

option(VOXEL_EDITOR_BUILD_TESTS "Build the headless editor tests" ON)

if(NOT TARGET voxel::engine)
    if(NOT DEFINED FETCHCONTENT_BASE_DIR)
        get_filename_component(VOXEL_FETCHCONTENT_CACHE
            "${CMAKE_CURRENT_SOURCE_DIR}/../../.fetchcontent-cache" ABSOLUTE)
        set(FETCHCONTENT_BASE_DIR "${VOXEL_FETCHCONTENT_CACHE}"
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
    src/app/console_log.cpp
    src/app/editor_app.cpp
    src/app/layout.cpp
    src/app/panel_registry.cpp
    src/app/session_server.cpp
    src/app/settings.cpp
    src/app/shortcuts.cpp
    src/app/subsystem.cpp
    src/app/theme.cpp
    src/authoring/bridge.cpp
    src/authoring/command.cpp
    src/authoring/document.cpp
    src/authoring/document_edit.cpp
    src/authoring/document_list.cpp
    src/panels/project_panel.cpp
    src/panels/console_panel.cpp
    src/panels/profiler_panel.cpp
    src/panels/hierarchy_panel.cpp
    src/panels/inspector_panel.cpp
    src/panels/property_table.cpp
    src/panels/search.cpp
    src/preview/bounds.cpp
    src/preview/editor_camera.cpp
    src/preview/preview.cpp
    src/run/game_launcher.cpp
    src/run/profile_feed.cpp
    src/run/project_builder.cpp
    src/subsystems/animation/animation_inspector.cpp
    src/subsystems/animation/animation_timeline.cpp
    src/subsystems/audio/audio_inspector.cpp
    src/subsystems/audio/audio_preview.cpp
    src/subsystems/audio/audio_resource_editor.cpp
    src/subsystems/camera/camera_inspector.cpp
    src/subsystems/light/light_inspector.cpp
    src/subsystems/particles/particle_effect_editor.cpp
    src/subsystems/particles/particle_widgets.cpp
    src/subsystems/particles/particles_subsystem.cpp
    src/subsystems/ui/ui_canvas.cpp
    src/subsystems/ui/ui_layout.cpp
    src/subsystems/ui/ui_preview.cpp
    src/subsystems/ui/ui_subsystem.cpp
    src/subsystems/voxel/voxel_inspector.cpp
    src/viewport/game_view.cpp
    src/viewport/gizmo_draw.cpp
    src/viewport/picking.cpp
    src/viewport/transform_gizmo.cpp
    src/viewport/viewport.cpp
)
add_library(voxel::editor_lib ALIAS voxel_editor_lib)
target_include_directories(voxel_editor_lib PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}/src")
target_include_directories(voxel_editor_lib PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}/../engine")
target_link_libraries(voxel_editor_lib PUBLIC voxel::engine)
target_compile_features(voxel_editor_lib PUBLIC cxx_std_23)
set_target_properties(voxel_editor_lib PROPERTIES CXX_EXTENSIONS OFF)
if(COMMAND voxel_enable_clang_tidy)
    voxel_enable_clang_tidy(voxel_editor_lib)
endif()

# The interface font comes from the system; the icon font does not, so it is
# fetched and pinned the way every other third-party dependency is, and copied
# beside the executable. A build without network access still runs: the editor
# falls back to text alone when the file is absent.
include(FetchContent)
FetchContent_Declare(
    LucideFont
    URL https://github.com/lucide-icons/lucide/releases/download/1.46.0/lucide-font-1.46.0.zip
    URL_HASH SHA256=9d31b16f2241119f85f05d518cfc20c85666da1dd7a9c34001b3102d3de8597a
    DOWNLOAD_EXTRACT_TIMESTAMP TRUE
)
FetchContent_MakeAvailable(LucideFont)

find_file(VOXEL_ICON_FONT lucide.ttf
    PATHS "${lucidefont_SOURCE_DIR}" "${lucidefont_SOURCE_DIR}/lucide-font"
    NO_DEFAULT_PATH)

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

if(VOXEL_ICON_FONT)
    add_custom_command(TARGET voxel_editor POST_BUILD
        COMMAND ${CMAKE_COMMAND} -E copy_if_different
            "${VOXEL_ICON_FONT}"
            "$<TARGET_FILE_DIR:voxel_editor>/fonts/lucide.ttf"
        VERBATIM)
else()
    message(WARNING
        "lucide.ttf was not found: the editor will render without icons")
endif()

add_custom_target(run_editor
    COMMAND $<TARGET_FILE:voxel_editor>
    DEPENDS voxel_editor
    WORKING_DIRECTORY $<TARGET_FILE_DIR:voxel_editor>
    USES_TERMINAL
)

if(VOXEL_EDITOR_BUILD_TESTS)
    enable_testing()
    add_executable(voxel_editor_tests
        tests/test_main.cpp
        tests/test_document_edit.cpp
        tests/test_workflow.cpp
        tests/test_history.cpp
        tests/test_selection.cpp
        tests/test_document.cpp
        tests/test_document_list.cpp
        tests/test_picking.cpp
        tests/test_editor_camera.cpp
        tests/test_search.cpp
        tests/test_settings.cpp
        tests/test_console_log.cpp
        tests/test_launcher_arguments.cpp
        tests/test_game_view.cpp
        tests/test_session_server.cpp
        tests/test_animation_editor.cpp
        tests/test_audio_editor.cpp
        tests/test_particle_editor.cpp
        tests/test_reload.cpp
        tests/test_ui_canvas.cpp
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
