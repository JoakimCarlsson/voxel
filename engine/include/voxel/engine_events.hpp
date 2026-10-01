#pragma once

#include <cstdint>
#include <string>
#include <voxel/handle.hpp>
#include <voxel/math.hpp>

namespace voxel {

/** @brief Stage of a contact. */
enum class ContactPhase : std::uint8_t { Began, Persisted, Ended };

/** @brief A contact between two entities. */
struct ContactEvent {
    ContactPhase phase{ContactPhase::Began};
    EntityHandle first{};
    EntityHandle second{};
    Vec3 point{};
    Vec3 normal{};
    float impulse{};
    float closing_speed{};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool operator==(const ContactEvent&) const noexcept = default;
};

/** @brief An animation event fired on a target. */
struct AnimationEvent {
    EntityHandle player{};
    EntityHandle target{};
    std::string clip;
    std::string name;
    float time{};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const AnimationEvent&) const noexcept = default;
};

/** @brief Whether an animation started or finished. */
enum class AnimationStatusKind : std::uint8_t { Started, Finished };

/** @brief A start or finish notification from an animation player. */
struct AnimationStatusEvent {
    EntityHandle player{};
    std::string clip;
    AnimationStatusKind status{AnimationStatusKind::Started};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const AnimationStatusEvent&) const noexcept = default;
};

/** @brief A voxel body fragmenting from a source. */
struct VoxelDestructionEvent {
    EntityHandle source{};
    EntityHandle fragment{};
    VoxelBodyHandle body{};
    bool retained_source{};

    /**
     * @brief Compares all members.
     * @return True when every member is equal.
     */
    [[nodiscard]] bool
    operator==(const VoxelDestructionEvent&) const noexcept = default;
};

} // namespace voxel
