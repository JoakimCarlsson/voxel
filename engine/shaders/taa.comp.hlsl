#include "frame.hlsli"

[[vk::binding(0, 1)]] VOXEL_READONLY [[vk::image_format("rgba32f")]]
RWTexture2D<float4> gbuffer_position;
[[vk::binding(1, 1)]] VOXEL_READONLY [[vk::image_format("r32ui")]]
RWTexture2D<uint> gbuffer_surface;
[[vk::binding(2, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> color_current;
[[vk::binding(3, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> color_history_in;
[[vk::binding(4, 1)]] VOXEL_READONLY [[vk::image_format("rg32ui")]]
RWTexture2D<uint2> color_meta_in;
[[vk::binding(5, 1)]] VOXEL_WRITEONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> color_history_out;
[[vk::binding(6, 1)]] VOXEL_WRITEONLY [[vk::image_format("rg32ui")]]
RWTexture2D<uint2> color_meta_out;
[[vk::binding(7, 1)]] VOXEL_READONLY [[vk::image_format("rgba16f")]]
RWTexture2D<float4> particle_light;

static const uint sky_surface = 0xffffffffu;
static const float history_limit = 20.0;

float3 history_at(float2 pixel, uint surface, float expected_distance,
                  bool edge, out float count) {
    const int2 base = int2(floor(pixel));
    const float2 fraction = frac(pixel);
    float3 sum = float3(0.0, 0.0, 0.0);
    float weight_sum = 0.0;
    count = 0.0;
    for (int y = 0; y <= 1; ++y) {
        for (int x = 0; x <= 1; ++x) {
            const int2 tap = base + int2(x, y);
            if (any(tap < 0) || any(uint2(tap) >= frame.extent)) {
                continue;
            }
            const uint2 meta = color_meta_in[tap];
            if (meta.x == 0u) {
                continue;
            }
            const bool same_surface = meta.y == surface;
            if (!same_surface && !edge) {
                continue;
            }
            if (same_surface && surface != sky_surface) {
                const float tolerance = 0.02 * expected_distance +
                                        0.5 * frame.voxel_size;
                if (abs(asfloat(meta.x) - expected_distance) > tolerance) {
                    continue;
                }
            }
            const float weight =
                (x == 0 ? 1.0 - fraction.x : fraction.x) *
                (y == 0 ? 1.0 - fraction.y : fraction.y);
            const float4 sample = color_history_in[tap];
            sum += sample.rgb * weight;
            weight_sum += weight;
            count += min(sample.a, history_limit) * weight *
                     (same_surface ? 1.0 : 0.25);
        }
    }
    if (weight_sum <= 0.0) {
        count = 0.0;
        return float3(0.0, 0.0, 0.0);
    }
    count /= weight_sum;
    return sum / weight_sum;
}

[numthreads(8, 8, 1)]
void main(uint3 thread_id : SV_DispatchThreadID) {
    const int2 px = int2(thread_id.xy);
    if (any(uint2(px) >= frame.extent)) {
        return;
    }
    const float4 position = gbuffer_position[px];
    const uint surface = position.w > 0.0 ? gbuffer_surface[px] : sky_surface;
    const float4 input_color = color_current[px];
    const float3 current = input_color.rgb;
    if (frame.taa_enabled == 0u) {
        color_history_out[px] = float4(current, 1.0);
        color_meta_out[px] =
            uint2(asuint(position.w > 0.0 ? position.w : 1.0), surface);
        return;
    }
    float3 low = current;
    float3 high = current;
    bool edge = false;
    for (int y = -1; y <= 1; ++y) {
        for (int x = -1; x <= 1; ++x) {
            const int2 tap = clamp(px + int2(x, y), int2(0, 0),
                                   int2(frame.extent) - 1);
            const float4 tap_position = gbuffer_position[tap];
            const uint tap_surface =
                tap_position.w > 0.0 ? gbuffer_surface[tap] : sky_surface;
            edge = edge || tap_surface != surface;
            const float3 color = color_current[tap].rgb;
            low = min(low, color);
            high = max(high, color);
        }
    }
    float3 result = current;
    float count = 1.0;
    if (frame.frame_index > 0u && frame.history_limit > 1u) {
        float3 previous;
        float expected_distance = 0.0;
        if (surface == sky_surface) {
            float3 origin;
            float3 direction;
            const float2 ndc =
                (float2(px) + 0.5) / float2(frame.extent) * 2.0 - 1.0;
            camera_ray(float2(ndc.x, -ndc.y), origin, direction);
            previous = frame.prev_camera_position + direction * 1000.0;
        } else {
            previous = previous_position(position.xyz, surface);
            expected_distance = length(previous - frame.prev_camera_position);
        }
        const float4 clip =
            mul(frame.prev_view_projection, float4(previous, 1.0));
        if (clip.w > 0.0) {
            const float2 pixel =
                (clip.xy / clip.w * 0.5 + 0.5) * float2(frame.extent) - 0.5;
            if (all(pixel >= -0.5) &&
                all(pixel <= float2(frame.extent) - 0.5)) {
                float history_count;
                const float3 history = history_at(pixel, surface,
                                                  expected_distance, edge,
                                                  history_count);
                if (history_count > 0.0) {
                    const float3 clipped = clamp(history, low, high);
                    const float contrast = length(history - clipped) /
                                           (length(high - low) + 0.01);
                    const float4 particle = particle_light[px];
                    const float reactive = max(input_color.a,
                        max(saturate(1.0 - particle.a),
                            saturate(max(max(particle.r, particle.g),
                                         particle.b) * 0.1)));
                    const float blend = max(max(1.0 - frame.taa_history_weight,
                                                1.0 / min(history_count + 1.0,
                                                          history_limit)),
                                            max(saturate(contrast), reactive));
                    result = lerp(clipped, current, blend);
                    count = min(history_count + 1.0, history_limit);
                }
            }
        }
    }
    color_history_out[px] = float4(result, count);
    color_meta_out[px] =
        uint2(asuint(position.w > 0.0 ? position.w : 1.0), surface);
}
