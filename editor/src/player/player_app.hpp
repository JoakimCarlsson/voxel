#pragma once

#include <filesystem>
#include <memory>
#include <string>
#include <voxel/app.hpp>
#include <voxel/asset_library.hpp>

namespace voxel::editor {

struct PlayerOptions {
    std::filesystem::path project;
    std::string scene;
};

class PlayerApp final : public App {
  public:
    explicit PlayerApp(PlayerOptions options);
    ~PlayerApp() override;

    void configure_input(InputMap& input_map) override;
    void start(Scene& scene) override;
    void update(Scene& scene, const FrameInfo& frame) override;

  private:
    void frame_scene(const Scene& scene);

    PlayerOptions options_;
    std::unique_ptr<AssetLibrary> assets_;
    CameraHandle camera_{};
    Vec3 target_{};
    float distance_{8.0F};
    float yaw_{};
    float pitch_{};
};

} // namespace voxel::editor
