#pragma once

#include <cstdint>
#include <string>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

enum class ContactPhase : std::uint8_t { Began, Persisted, Ended };

struct ContactEvent {
    ContactPhase phase{ContactPhase::Began};
    EntityHandle first{};
    EntityHandle second{};
    Vec3 point{};
    Vec3 normal{};
    float impulse{};
    float closing_speed{};

    [[nodiscard]] bool operator==(const ContactEvent&) const noexcept = default;
};

struct AnimationEvent {
    EntityHandle player{};
    EntityHandle target{};
    std::string clip;
    std::string name;
    float time{};

    [[nodiscard]] bool
    operator==(const AnimationEvent&) const noexcept = default;
};

enum class AnimationStatusKind : std::uint8_t { Started, Finished };

struct AnimationStatusEvent {
    EntityHandle player{};
    std::string clip;
    AnimationStatusKind status{AnimationStatusKind::Started};

    [[nodiscard]] bool
    operator==(const AnimationStatusEvent&) const noexcept = default;
};

struct VoxelDestructionEvent {
    EntityHandle source{};
    EntityHandle fragment{};
    VoxelBodyHandle body{};
    bool retained_source{};

    [[nodiscard]] bool
    operator==(const VoxelDestructionEvent&) const noexcept = default;
};

} // namespace voxel
