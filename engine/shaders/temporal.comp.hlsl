#include "frame.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba32f")]]
RWTexture2D<float4> gbuffer_position;
[[vk::binding(1, 1)]] VOXEL_READONLY [[vk::image_format("r32ui")]]
RWTexture2D<uint> gbuffer_surface;
[[vk::binding(2, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> visibility_noisy;
[[vk::binding(3, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> history_visibility_in;
[[vk::binding(4, 1)]] VOXEL_READONLY [[vk::image_format("rgba32ui")]]
RWTexture2D<uint4> history_meta_in;
[[vk::binding(5, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> history_visibility_out;
[[vk::binding(6, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba32ui")]]
RWTexture2D<uint4> history_meta_out;
[[vk::binding(7, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> filter_out;

static const float clamp_sigma = 2.5;
static const float clamp_floor = 0.02;
static const float anti_lag_strength = 2.0;
static const float fast_history_limit = 2.0;
static const float fast_blend_noise =
    1.0 / (2.0 * fast_history_limit - 1.0);
static const float uniform_range = 0.01;
static const float disagreement = 0.75;
static const int moment_radius = 1;
static const float tap_weight_floor = 1e-2;

struct History {
    float3 mean;
    float3 fast;
    float count;
};

bool tap_valid(int2 tap, uint surface, float expected_distance) {
    if (any(tap < 0) || any(uint2(tap) >= visibility_extent())) {
        return false;
    }
    const uint4 meta = history_meta_in[tap];
    if (asfloat(meta.y) <= 0.0 || meta.z != surface) {
        return false;
    }
    const float previous_distance = asfloat(meta.x);
    const float tolerance = 0.02 * expected_distance + 0.5 * frame.voxel_size;
    return abs(previous_distance - expected_distance) < tolerance;
}

float3 fast_of(float4 visibility, uint packed) {
    return float3(visibility.w, f16tof32(packed), f16tof32(packed >> 16u));
}

float3 previous_position(float3 position, uint surface) {
    const uint grid = surface_grid(surface);
    const GridRecord current = grids[grid];
    const GridRecord previous = previous_grids[grid];
    const float3 local = world_to_grid(current, position - current.origin);
    return previous.origin + grid_to_world(previous, local);
}

History reproject(float3 position, uint surface) {
    History history;
    history.mean = float3(0.0, 0.0, 0.0);
    history.fast = float3(0.0, 0.0, 0.0);
    history.count = 0.0;
    const float3 previous = previous_position(position, surface);
    const float4 clip =
        mul(frame.prev_view_projection, float4(previous, 1.0));
    if (clip.w <= 0.0) {
        return history;
    }
    const float expected_distance =
        length(previous - frame.prev_camera_position);
    const float2 uv = clip.xy / clip.w * 0.5 + 0.5;
    const float2 prev_px = (uv * float2(frame.extent) - 0.5) * 0.5;
    const int2 base = int2(floor(prev_px));
    const float2 f = frac(prev_px);
    const float weights[4] = {
        (1.0 - f.x) * (1.0 - f.y) + tap_weight_floor,
        f.x * (1.0 - f.y) + tap_weight_floor,
        (1.0 - f.x) * f.y + tap_weight_floor, f.x * f.y + tap_weight_floor};
    const int2 offsets[4] = {int2(0, 0), int2(1, 0), int2(0, 1), int2(1, 1)};
    float weight_sum = 0.0;
    float count = 1e6;
    for (int i = 0; i < 4; ++i) {
        const int2 tap = base + offsets[i];
        if (!tap_valid(tap, surface, expected_distance)) {
            continue;
        }
        const float4 visibility = history_visibility_in[tap];
        const uint4 meta = history_meta_in[tap];
        history.mean += visibility.xyz * weights[i];
        history.fast += fast_of(visibility, meta.w) * weights[i];
        weight_sum += weights[i];
        count = min(count, asfloat(meta.y));
    }
    if (weight_sum <= 0.0) {
        return history;
    }
    history.mean /= weight_sum;
    history.fast /= weight_sum;
    history.count = count;
    return history;
}

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const int2 px = int2(thread_id.xy);
    if (any(uint2(px) >= visibility_extent())) {
        return;
    }
    const int2 gpx = representative_pixel(px);
    const float4 position = gbuffer_position[gpx];
    const float3 noisy = visibility_noisy[px].xyz;
    if (position.w <= 0.0) {
        history_visibility_out[px] = float4(noisy, 0.0);
        history_meta_out[px] = uint4(0u, 0u, 0u, 0u);
        filter_out[px] = float4(noisy, 1.0);
        return;
    }
    const uint surface = gbuffer_surface[gpx];
    History history = reproject(position.xyz, surface);

    float3 mean = noisy;
    float3 fast = noisy;
    float taps = 1.0;
    float count = 1.0;
    if (history.count > 0.0) {
        float3 low = float3(1.0, 1.0, 1.0);
        float3 high = float3(0.0, 0.0, 0.0);
        float3 sum = float3(0.0, 0.0, 0.0);
        taps = 0.0;
        for (int y = -moment_radius; y <= moment_radius; ++y) {
            for (int x = -moment_radius; x <= moment_radius; ++x) {
                const int2 tap = px + int2(x, y);
                if (any(tap < 0) || any(uint2(tap) >= visibility_extent()) ||
                    gbuffer_surface[representative_pixel(tap)] != surface ||
                    gbuffer_position[representative_pixel(tap)].w <= 0.0) {
                    continue;
                }
                const float3 value = visibility_noisy[tap].xyz;
                low = min(low, value);
                high = max(high, value);
                sum += value;
                taps += 1.0;
            }
        }
        const float3 spatial_mean = sum / taps;

        fast = lerp(history.fast, spatial_mean,
                    1.0 / min(history.count + 1.0, fast_history_limit));
        const float3 deviation =
            sqrt(saturate(fast * (1.0 - fast)) * fast_blend_noise / taps) +
            clamp_floor;
        float3 clamped = clamp(history.mean, fast - clamp_sigma * deviation,
                               fast + clamp_sigma * deviation);
        const bool3 overturned = and((high - low) < uniform_range,
                                     abs(clamped - spatial_mean) > disagreement);
        clamped = select(overturned, spatial_mean, clamped);
        fast = select(overturned, spatial_mean, fast);
        const float3 excess = abs(history.mean - clamped) / deviation;
        const float lag = max(max(excess.x, excess.y), excess.z);

        count = min(history.count * exp(-anti_lag_strength * lag * lag) + 1.0,
                    float(max(frame.history_limit, 1u)));
        mean = lerp(clamped, noisy, 1.0 / count);
    }
    history_visibility_out[px] = float4(mean, fast.x);
    history_meta_out[px] =
        uint4(asuint(position.w), asuint(count), surface,
              f32tof16(fast.y) | (f32tof16(fast.z) << 16u));
    filter_out[px] = float4(mean, 1.0 / count);
}
