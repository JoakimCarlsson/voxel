add_executable(voxel_game src/main.cpp src/fps_controller.cpp
                          src/orbit_controller.cpp src/view_feel.cpp)
if(COMMAND voxel_enable_clang_tidy)
    voxel_enable_clang_tidy(voxel_game)
endif()
target_link_libraries(voxel_game PRIVATE voxel::engine)
target_compile_features(voxel_game PRIVATE cxx_std_23)
set_target_properties(voxel_game PROPERTIES CXX_EXTENSIONS OFF)

if(APPLE AND Vulkan_LIBRARY)
    get_filename_component(VOXEL_VULKAN_LIBRARY_DIR "${Vulkan_LIBRARY}" DIRECTORY)
    set(VOXEL_RUN_LAUNCHER ${CMAKE_COMMAND} -E env
        "DYLD_LIBRARY_PATH=${VOXEL_VULKAN_LIBRARY_DIR}")
endif()

add_custom_target(run
    COMMAND ${VOXEL_RUN_LAUNCHER} $<TARGET_FILE:voxel_game>
    DEPENDS voxel_game
    WORKING_DIRECTORY $<TARGET_FILE_DIR:voxel_game>
    USES_TERMINAL
)
