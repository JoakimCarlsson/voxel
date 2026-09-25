#ifndef VOXEL_WORLD_PASS_HLSLI
#define VOXEL_WORLD_PASS_HLSLI

struct WorldPass {
    int3 min;
    uint value;
    uint3 size;
    uint count;
};

[[vk::push_constant]] WorldPass pc;

#endif
