#include "scenario.hpp"
#include "scenarios/atmosphere.hpp"

#include <array>
#include <cstdio>

namespace voxel::bench {

namespace {

constexpr std::array<Condition, 8> conditions{{
    {"clear", 0.18F, 1.0F, 0.8F, 0.0F, 3.0F, 0.0F, 0.0F, 0.0F},
    {"cloudy", 0.55F, 1.1F, 0.75F, 0.0F, 6.0F, 0.0F, 0.0F, 0.0F},
    {"overcast", 0.92F, 1.6F, 0.35F, 0.004F, 7.0F, 0.0F, 0.0F, 0.0F},
    {"drizzle", 0.94F, 1.8F, 0.3F, 0.009F, 5.0F, 0.35F, 0.0F, 0.0F},
    {"rain", 0.97F, 2.2F, 0.4F, 0.014F, 9.0F, 0.8F, 0.0F, 0.0F},
    {"storm", 1.0F, 2.8F, 0.85F, 0.02F, 17.0F, 1.0F, 0.0F, 1.0F},
    {"snow", 0.93F, 1.7F, 0.3F, 0.012F, 4.0F, 0.0F, 0.7F, 0.0F},
    {"blizzard", 1.0F, 2.4F, 0.3F, 0.03F, 15.0F, 0.0F, 1.0F, 0.0F},
}};

/** Steps through weather conditions from clear to blizzard. */
class Weather final : public Scenario {
  public:
    /** Returns the scenario name, "weather". */
    [[nodiscard]] std::string_view name() const override {
        return "weather";
    }

    /** Returns the load unit, "fps". */
    [[nodiscard]] std::string_view unit() const override {
        return "fps";
    }

    /** Returns the load of the first stage: 1. */
    [[nodiscard]] std::uint32_t first_units() const override {
        return 1;
    }

    /**
     * Returns the frames at the start of a stage that are not measured: 90.
     */
    [[nodiscard]] std::uint64_t warmup_frames() const override {
        return 90;
    }

    /** Returns the number of fixed stages: one per condition. */
    [[nodiscard]] std::uint32_t stage_count() const override {
        return static_cast<std::uint32_t>(conditions.size());
    }

    /** Builds the atmosphere scene and applies the first condition. */
    void build(Scene& scene) override {
        atmosphere_.build(scene);
        atmosphere_.apply(scene, conditions.front());
    }

    /** Applies the condition of the new stage. */
    void raise(Scene& scene, UnitRange range) override {
        index_ = range.to - 1;
        atmosphere_.apply(scene, conditions[index_]);
    }

    /** Ticks the atmosphere scene. */
    void tick(Scene& scene, std::uint64_t frame) override {
        atmosphere_.tick(scene, frame);
    }

    /** Returns the name of the current condition. */
    [[nodiscard]] std::string verdict(const Scene&) const override {
        return conditions[index_].name;
    }

    /** Looks at the district from a distance. */
    [[nodiscard]] CameraShot shot(std::uint32_t) const override {
        return {{0.0F, 3.0F, 0.0F}, 60.0F, 24.0F};
    }

  private:
    AtmosphereScene atmosphere_;
    std::size_t index_{};
};

} // namespace

std::unique_ptr<Scenario> make_weather() {
    return std::make_unique<Weather>();
}

} // namespace voxel::bench
