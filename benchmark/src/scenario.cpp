#include "scenario.hpp"

#include <limits>
#include <numbers>

namespace voxel::bench {

void Scenario::tick(Scene&, std::uint64_t) {}

bool Scenario::acceptable(const Scene&) const {
    return true;
}

std::string Scenario::verdict(const Scene&) const {
    return {};
}

std::uint64_t Scenario::warmup_frames() const {
    return 2;
}

bool Scenario::controls_camera() const {
    return false;
}

std::uint32_t Scenario::stage_count() const {
    return 0;
}

double Scenario::growth() const {
    return std::numbers::sqrt2;
}

std::uint32_t Scenario::last_units() const {
    return std::numeric_limits<std::uint32_t>::max();
}

std::vector<std::unique_ptr<Scenario>> make_scenarios() {
    std::vector<std::unique_ptr<Scenario>> result;
    result.push_back(make_pile());
    result.push_back(make_rain());
    result.push_back(make_barrage());
    result.push_back(make_demolition());
    result.push_back(make_city());
    result.push_back(make_lights());
    result.push_back(make_smoke());
    result.push_back(make_terrain());
    result.push_back(make_clouds());
    result.push_back(make_weather());
    result.push_back(make_sparse());
    result.push_back(make_churn());
    result.push_back(make_bullets());
    return result;
}

std::unique_ptr<Scenario> make_scenario(std::string_view name) {
    for (auto& scenario : make_scenarios()) {
        if (scenario->name() == name) {
            return std::move(scenario);
        }
    }
    return nullptr;
}

std::vector<std::string_view> scenario_names() {
    return {"pile",    "rain",       "sparse", "barrage", "bullets",
            "churn",   "demolition", "city",   "lights",  "smoke",
            "terrain", "clouds",     "weather"};
}

} // namespace voxel::bench
