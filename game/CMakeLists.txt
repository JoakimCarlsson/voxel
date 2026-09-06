add_executable(voxel_game src/main.cpp)
if(COMMAND voxel_enable_clang_tidy)
    voxel_enable_clang_tidy(voxel_game)
endif()
target_link_libraries(voxel_game PRIVATE voxel::engine)
target_compile_features(voxel_game PRIVATE cxx_std_23)
set_target_properties(voxel_game PROPERTIES CXX_EXTENSIONS OFF)

add_custom_target(run
    COMMAND $<TARGET_FILE:voxel_game>
    DEPENDS voxel_game
    WORKING_DIRECTORY $<TARGET_FILE_DIR:voxel_game>
    USES_TERMINAL
)
