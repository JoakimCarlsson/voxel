#pragma once

#include <cstdint>
#include <voxel/input.hpp>
#include <voxel/scene.hpp>

namespace voxel {

struct FrameInfo {
    double elapsed_seconds{};
    float delta_seconds{};
    std::uint64_t frame_index{};
    std::uint32_t physics_steps{};
};

class App {
  public:
    App() = default;
    virtual ~App() = default;

    App(const App&) = delete;
    App& operator=(const App&) = delete;

    virtual void configure_input(InputMap& input_map);
    virtual void start(Scene& scene) = 0;
    virtual void update(Scene& scene, const FrameInfo& frame,
                        const Input& input) = 0;
};

} // namespace voxel
