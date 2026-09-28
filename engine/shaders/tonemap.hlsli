#ifndef VOXEL_TONEMAP_HLSLI
#define VOXEL_TONEMAP_HLSLI

static const float aces_input_scale = 0.6;
static const float hue_rolloff_stops = 5.0;

float3 aces(float3 color) {
    const float3 x = color * aces_input_scale;
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0,
                 1.0);
}

float3 aces_preserving_hue(float3 color) {
    const float peak = max(max(color.r, color.g), color.b);
    if (peak <= 1e-6) {
        return float3(0.0, 0.0, 0.0);
    }
    const float mapped = aces(float3(peak, peak, peak)).r;
    const float highlight =
        saturate(log2(max(peak * aces_input_scale, 1.0)) / hue_rolloff_stops);
    return lerp(color * (mapped / peak), aces(color), highlight);
}

#endif
