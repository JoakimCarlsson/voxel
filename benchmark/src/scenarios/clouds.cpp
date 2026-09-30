#include "scenario.hpp"
#include "scenarios/atmosphere.hpp"

#include <array>

namespace voxel::bench {

namespace {

struct CloudSetting {
    const char* name{};
    bool enabled{};
    float coverage{};
    float density{};
    float type{};
    bool shadows{};
};

constexpr std::array<CloudSetting, 7> settings{{
    {"off", false, 0.0F, 1.0F, 0.5F, true},
    {"few", true, 0.18F, 1.0F, 0.8F, true},
    {"scattered", true, 0.35F, 1.0F, 0.75F, true},
    {"broken", true, 0.55F, 1.1F, 0.75F, true},
    {"overcast", true, 0.92F, 1.6F, 0.35F, true},
    {"heavy", true, 1.0F, 2.8F, 0.85F, true},
    {"heavy without shadows", true, 1.0F, 2.8F, 0.85F, false},
}};

class Clouds final : public Scenario {
  public:
    [[nodiscard]] std::string_view name() const override {
        return "clouds";
    }

    [[nodiscard]] std::string_view unit() const override {
        return "fps";
    }

    [[nodiscard]] std::uint32_t first_units() const override {
        return 1;
    }

    [[nodiscard]] std::uint64_t warmup_frames() const override {
        return 90;
    }

    [[nodiscard]] std::uint32_t stage_count() const override {
        return static_cast<std::uint32_t>(settings.size());
    }

    void build(Scene& scene) override {
        atmosphere_.build(scene);
        sun_ = scene.directional_lights().front();
        apply(scene, settings.front());
    }

    void raise(Scene& scene, UnitRange range) override {
        index_ = range.to - 1;
        apply(scene, settings[index_]);
    }

    void tick(Scene& scene, std::uint64_t frame) override {
        atmosphere_.tick(scene, frame);
    }

    [[nodiscard]] std::string verdict(const Scene&) const override {
        return settings[index_].name;
    }

    [[nodiscard]] CameraShot shot(std::uint32_t) const override {
        return {{0.0F, 3.0F, 0.0F}, 60.0F, 24.0F};
    }

  private:
    void apply(Scene& scene, const CloudSetting& setting) {
        atmosphere_.apply(scene,
                          {setting.name, setting.coverage, setting.density,
                           setting.type, 0.0F, 3.0F, 0.0F, 0.0F, 0.0F});
        voxel::Clouds clouds = scene.environment().clouds();
        clouds.enabled = setting.enabled;
        scene.environment().set_clouds(clouds);
        scene.directional_light(sun_).set_cloud_shadow_enabled(setting.shadows);
    }

    AtmosphereScene atmosphere_;
    DirectionalLightHandle sun_{};
    std::size_t index_{};
};

} // namespace

std::unique_ptr<Scenario> make_clouds() {
    return std::make_unique<Clouds>();
}

} // namespace voxel::bench
