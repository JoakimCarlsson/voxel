#pragma once

#include "physics/contact.hpp"

#include <voxel/math.hpp>
#include <voxel/rigid_body.hpp>

namespace voxel {

struct BodyDelta {
    Vec3 position{};
    Quat rotation{};
};

struct SolverContext {
    float h{};
    float inv_h{};
    Softness contact_softness{};
    Softness static_softness{};
    float push_out_speed{};
    float restitution_threshold{};
    float linear_slop{};
};

struct KinematicMotion {
    Vec3 velocity{};
    Vec3 angular_velocity{};
    Vec3 center{};
};

struct ContactBodies {
    RigidBody* a{};
    RigidBody* b{};
    const BodyDelta* delta_a{};
    const BodyDelta* delta_b{};
    const KinematicMotion* motion_b{};
};

void prepare_contact(Contact& contact, const ContactBodies& bodies,
                     const SolverContext& context) noexcept;
void warm_start_contact(Contact& contact, const ContactBodies& bodies) noexcept;
void solve_contact(Contact& contact, const ContactBodies& bodies,
                   const SolverContext& context, bool use_bias) noexcept;
void apply_restitution(Contact& contact, const ContactBodies& bodies,
                       const SolverContext& context) noexcept;

} // namespace voxel
