#include "scenario.hpp"
#include "scenarios/staging.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

namespace voxel::bench {

namespace {

constexpr std::uint32_t lattice = 40;
constexpr float lattice_pitch = 0.6F;
constexpr float bullet_speed = 200.0F;
constexpr float tunnel_depth = 0.15F;

class Bullets final : public Scenario {
  public:
    [[nodiscard]] std::string_view name() const override {
        return "bullets";
    }

    [[nodiscard]] std::string_view unit() const override {
        return "bullets";
    }

    [[nodiscard]] std::uint32_t first_units() const override {
        return 50;
    }

    void build(Scene& scene) override {
        scene.destruction_settings().enabled = false;
        add_camera_and_sun(scene);
        add_arena(scene, {{0.0F, 0.0F, 0.0F},
                          max_grid_voxels,
                          max_grid_voxels,
                          2,
                          MaterialType::Unbreakable});
    }

    void raise(Scene& scene, UnitRange range) override {
        for (std::uint32_t index = range.from; index < range.to; ++index) {
            const std::uint32_t cell = index % (lattice * lattice);
            const std::uint32_t layer = index / (lattice * lattice);
            const std::uint32_t row = cell / lattice;
            const Vec3 position{1.0F + lattice_pitch *
                                           static_cast<float>(cell % lattice),
                                6.0F + 0.8F * static_cast<float>(layer),
                                1.0F + lattice_pitch * static_cast<float>(row)};
            bullets_.push_back(add_projectile(scene, position, 3,
                                              MaterialType::HeavyMetal,
                                              {0.0F, -bullet_speed, 0.0F}));
        }
    }

    [[nodiscard]] std::string verdict(const Scene& scene) const override {
        std::uint32_t tunnelled = 0;
        for (const RigidBodyHandle handle : bullets_) {
            tunnelled +=
                scene.rigid_body(handle).position().y < -tunnel_depth ? 1U : 0U;
        }
        char text[64];
        std::snprintf(text, sizeof text, "tunnelled %u of %zu", tunnelled,
                      bullets_.size());
        return text;
    }

    [[nodiscard]] CameraShot shot(std::uint32_t) const override {
        return {{12.5F, 0.0F, 12.5F}, 20.0F, 14.0F};
    }

  private:
    std::vector<RigidBodyHandle> bullets_;
};

} // namespace

std::unique_ptr<Scenario> make_bullets() {
    return std::make_unique<Bullets>();
}

} // namespace voxel::bench
