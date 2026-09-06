#pragma once

namespace voxel {

struct PhysicsMaterial {
    float density{1000.0F};
    float friction{0.6F};
    float restitution{0.0F};
    float rolling_resistance{0.0F};
};

} // namespace voxel
