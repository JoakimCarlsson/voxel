#ifndef VOXEL_TONEMAP_HLSLI
#define VOXEL_TONEMAP_HLSLI

static const float aces_input_scale = 0.6;

float3 aces(float3 color) {
    const float3 x = color * aces_input_scale;
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0,
                 1.0);
}

#endif
