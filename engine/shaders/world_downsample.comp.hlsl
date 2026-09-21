#include "frame.hlsli"

struct Level {
    uint level;
};

[[vk::push_constant]] Level pc;

int3 image_size(uint level) {
    uint3 size;
    if (level == 0u) {
        world_occupancy[0].GetDimensions(size.x, size.y, size.z);
    } else if (level == 1u) {
        world_occupancy[1].GetDimensions(size.x, size.y, size.z);
    } else if (level == 2u) {
        world_occupancy[2].GetDimensions(size.x, size.y, size.z);
    } else {
        world_occupancy[3].GetDimensions(size.x, size.y, size.z);
    }
    return int3(size);
}

uint source_value(int3 source) {
    if (pc.level == 0u) {
        uint3 size;
        world_ids.GetDimensions(size.x, size.y, size.z);
        if (any(source >= int3(size))) {
            return 0u;
        }
        return world_ids[uint3(source)];
    }
    if (any(source >= image_size(pc.level - 1u))) {
        return 0u;
    }
    if (pc.level == 1u) {
        return world_occupancy[0][uint3(source)];
    }
    if (pc.level == 2u) {
        return world_occupancy[1][uint3(source)];
    }
    return world_occupancy[2][uint3(source)];
}

void store(int3 target, uint value) {
    if (pc.level == 0u) {
        world_occupancy[0][uint3(target)] = value;
    } else if (pc.level == 1u) {
        world_occupancy[1][uint3(target)] = value;
    } else if (pc.level == 2u) {
        world_occupancy[2][uint3(target)] = value;
    } else {
        world_occupancy[3][uint3(target)] = value;
    }
}

[numthreads(4, 4, 4)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const int3 target = int3(thread_id);
    if (any(target >= image_size(pc.level))) {
        return;
    }

    uint any_set = 0u;
    for (int z = 0; z < 2; ++z) {
        for (int y = 0; y < 2; ++y) {
            for (int x = 0; x < 2; ++x) {
                any_set |= source_value(target * 2 + int3(x, y, z));
            }
        }
    }

    store(target, any_set != 0u ? 1u : 0u);
}
