#include "frame.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba32f")]]
RWTexture2D<float4> gbuffer_position;
[[vk::binding(1, 1)]] VOXEL_READONLY [[vk::image_format("r32ui")]]
RWTexture2D<uint> gbuffer_surface;
[[vk::binding(2, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> irradiance_noisy;
[[vk::binding(3, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> history_irradiance_in;
[[vk::binding(4, 1)]] VOXEL_READONLY [[vk::image_format("rgba32ui")]]
RWTexture2D<uint4> history_meta_in;
[[vk::binding(5, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> history_irradiance_out;
[[vk::binding(6, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba32ui")]]
RWTexture2D<uint4> history_meta_out;
[[vk::binding(7, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> specular_noisy;
[[vk::binding(8, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> history_specular_in;
[[vk::binding(9, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> history_specular_out;

static const float clamp_sigma = 2.0;
static const float clamp_floor = 0.02;
static const float drift_decay = 8.0;
static const float neighbourhood_taps = 9.0;

struct Bounds {
    float4 lo;
    float4 hi;
};

Bounds bounds_of(float4 sum, float4 sum_squares) {
    const float4 mean = sum / neighbourhood_taps;
    const float4 deviation =
        sqrt(max(sum_squares / neighbourhood_taps - mean * mean, 0.0)) +
        clamp_floor * abs(mean);
    Bounds bounds;
    bounds.lo = mean - clamp_sigma * deviation;
    bounds.hi = mean + clamp_sigma * deviation;
    return bounds;
}

bool tap_valid(int2 tap, uint surface, float expected_distance, out uint count) {
    count = 0u;
    if (any(tap < 0) || any(uint2(tap) >= frame.extent)) {
        return false;
    }
    const uint4 meta = history_meta_in[tap];
    count = meta.y;
    if (count == 0u || meta.z != surface) {
        return false;
    }
    const float previous_distance = asfloat(meta.x);
    const float tolerance = 0.02 * expected_distance + 0.5 * frame.voxel_size;
    return abs(previous_distance - expected_distance) < tolerance;
}

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const int2 px = int2(thread_id.xy);
    if (any(uint2(px) >= frame.extent)) {
        return;
    }
    const float4 position = gbuffer_position[px];
    const float4 noisy = irradiance_noisy[px];
    const float4 noisy_specular = specular_noisy[px];
    if (position.w <= 0.0) {
        history_irradiance_out[px] = noisy;
        history_specular_out[px] = noisy_specular;
        history_meta_out[px] = uint4(0u, 0u, 0u, 0u);
        return;
    }
    const uint surface = gbuffer_surface[px];
    const float expected_distance =
        length(position.xyz - frame.prev_camera_position);

    float4 history = float4(0.0, 0.0, 0.0, 0.0);
    float4 history_specular = float4(0.0, 0.0, 0.0, 0.0);
    float weight_sum = 0.0;
    uint min_count = 0xFFFFu;
    const float4 clip = mul(frame.prev_view_projection, float4(position.xyz, 1.0));
    if (clip.w > 0.0) {
        const float2 uv = clip.xy / clip.w * 0.5 + 0.5;
        const float2 prev_px = uv * float2(frame.extent) - 0.5;
        const int2 base = int2(floor(prev_px));
        const float2 f = frac(prev_px);
        const float weights[4] = {(1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y),
                                  (1.0 - f.x) * f.y, f.x * f.y};
        const int2 offsets[4] = {int2(0, 0), int2(1, 0), int2(0, 1), int2(1, 1)};
        for (int i = 0; i < 4; ++i) {
            const int2 tap = base + offsets[i];
            uint count;
            if (tap_valid(tap, surface, expected_distance, count)) {
                history += history_irradiance_in[tap] * weights[i];
                history_specular += history_specular_in[tap] * weights[i];
                weight_sum += weights[i];
                min_count = min(min_count, count);
            }
        }
    }

    float4 result = noisy;
    float4 result_specular = noisy_specular;
    uint count = 1u;
    if (weight_sum > 1e-4) {
        history /= weight_sum;
        history_specular /= weight_sum;

        float4 sum = float4(0.0, 0.0, 0.0, 0.0);
        float4 sum_squares = float4(0.0, 0.0, 0.0, 0.0);
        float4 specular_sum = float4(0.0, 0.0, 0.0, 0.0);
        float4 specular_sum_squares = float4(0.0, 0.0, 0.0, 0.0);
        for (int y = -1; y <= 1; ++y) {
            for (int x = -1; x <= 1; ++x) {
                const int2 tap = clamp(px + int2(x, y), int2(0, 0),
                                       int2(frame.extent) - 1);
                const float4 value = irradiance_noisy[tap];
                sum += value;
                sum_squares += value * value;
                const float4 specular_value = specular_noisy[tap];
                specular_sum += specular_value;
                specular_sum_squares += specular_value * specular_value;
            }
        }
        const Bounds bounds = bounds_of(sum, sum_squares);
        const Bounds specular_bounds =
            bounds_of(specular_sum, specular_sum_squares);
        const float4 clamped = clamp(history, bounds.lo, bounds.hi);
        const float4 clamped_specular =
            clamp(history_specular, specular_bounds.lo, specular_bounds.hi);

        const float drift = length(history - clamped) /
                            (length(0.5 * (bounds.lo + bounds.hi)) + 1e-3);
        count = min(min_count + 1u, max(frame.history_limit, 1u));
        count = max(uint(float(count) / (1.0 + drift * drift_decay)), 1u);
        const float blend = 1.0 / float(count);
        result = lerp(clamped, noisy, blend);
        result_specular = lerp(clamped_specular, noisy_specular, blend);
    }
    history_irradiance_out[px] = result;
    history_specular_out[px] = result_specular;
    history_meta_out[px] = uint4(asuint(position.w), count, surface, 0u);
}
