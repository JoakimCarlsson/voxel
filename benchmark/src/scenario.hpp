#pragma once

#include <cstdint>
#include <memory>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/scene.hpp>

namespace voxel::bench {

struct CameraShot {
    Vec3 target{};
    float distance{20.0F};
    float height{8.0F};
    float yaw{};
};

struct UnitRange {
    std::uint32_t from{};
    std::uint32_t to{};
};

class Scenario {
  public:
    virtual ~Scenario() = default;

    [[nodiscard]] virtual std::string_view name() const = 0;
    [[nodiscard]] virtual std::string_view unit() const = 0;
    [[nodiscard]] virtual std::uint32_t first_units() const = 0;
    [[nodiscard]] virtual double growth() const;
    [[nodiscard]] virtual std::uint32_t stage_count() const;
    [[nodiscard]] virtual std::uint32_t last_units() const;
    [[nodiscard]] virtual bool controls_camera() const;
    [[nodiscard]] virtual std::uint64_t warmup_frames() const;
    virtual void build(Scene& scene) = 0;
    virtual void tick(Scene& scene, std::uint64_t frame);
    [[nodiscard]] virtual std::string verdict(const Scene& scene) const;
    [[nodiscard]] virtual bool acceptable(const Scene& scene) const;
    virtual void raise(Scene& scene, UnitRange range) = 0;
    [[nodiscard]] virtual CameraShot shot(std::uint32_t units) const = 0;
};

[[nodiscard]] std::vector<std::unique_ptr<Scenario>> make_scenarios();
[[nodiscard]] std::unique_ptr<Scenario> make_scenario(std::string_view name);
[[nodiscard]] std::vector<std::string_view> scenario_names();

std::unique_ptr<Scenario> make_barrage();
std::unique_ptr<Scenario> make_rain();
std::unique_ptr<Scenario> make_pile();
std::unique_ptr<Scenario> make_bullets();
std::unique_ptr<Scenario> make_demolition();
std::unique_ptr<Scenario> make_city();
std::unique_ptr<Scenario> make_lights();
std::unique_ptr<Scenario> make_smoke();
std::unique_ptr<Scenario> make_terrain();
std::unique_ptr<Scenario> make_clouds();
std::unique_ptr<Scenario> make_weather();
std::unique_ptr<Scenario> make_sparse();
std::unique_ptr<Scenario> make_churn();

} // namespace voxel::bench
