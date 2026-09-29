#include "precipitation.hlsli"

struct VertexOut {
    float4 position : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
    [[vk::location(1)]] nointerpolation float4 shade : TEXCOORD1;
    [[vk::location(2)]] nointerpolation uint shape : TEXCOORD2;
};

static const float2 corners[6] = {float2(-1.0, -1.0), float2(1.0, -1.0),
                                  float2(1.0, 1.0),   float2(-1.0, -1.0),
                                  float2(1.0, 1.0),   float2(-1.0, 1.0)};
static const float minimum_pixels = 1.4;
static const float ambient_share = 0.6;
static const float near_fade_start = 0.3;
static const float near_fade_end = 1.2;
static const float snow_wobble = 0.35;
static const float two_pi = 6.28318530718;
static const float streak_alpha = 0.22;
static const float flake_alpha = 0.85;

VertexOut culled() {
    VertexOut output;
    output.position = float4(2.0, 2.0, 2.0, 1.0);
    output.uv = float2(0.0, 0.0);
    output.shade = float4(0.0, 0.0, 0.0, 0.0);
    output.shape = 0u;
    return output;
}

float henyey_greenstein(float cos_theta, float g) {
    const float g2 = g * g;
    return (1.0 - g2) / (4.0 * 3.14159265 * pow(1.0 + g2 - 2.0 * g * cos_theta, 1.5));
}

float3 precipitation_radiance(float3 position, float3 view_direction,
                              float forward, float base) {
    float3 radiance = frame.ambient * ambient_share;
    for (uint index = 0u; index < frame.light_count; ++index) {
        const Light light = lights[index];
        LightSample sample;
        if ((light.flags & flag_lights_scene) == 0u ||
            !sample_light(light, position, float2(0.0, 0.0), sample)) {
            continue;
        }
        const float phase = henyey_greenstein(dot(view_direction, sample.direction), forward);
        radiance += light.radiance * (sample.attenuation * (phase + base));
    }
    return radiance * frame.precipitation_color * frame.precipitation_brightness;
}

float3 hash3(uint id, uint salt) {
    const uint seed = id * 0x9e3779b1u + salt * 0x85ebca6bu;
    return float3(weather_unit(seed + 1u), weather_unit(seed + 2u),
                  weather_unit(seed + 3u));
}

float volume_fade(float3 offset) {
    const float radial = max(abs(offset.x), abs(offset.z)) / frame.precipitation_radius;
    const float vertical = abs(offset.y) / (frame.precipitation_height * 0.5);
    return 1.0 - smoothstep(0.7, 1.0, max(radial, vertical));
}

float near_fade(float distance) {
    return smoothstep(near_fade_start, near_fade_end, distance);
}

float pixels_per_world(float w) {
    return abs(frame.view_projection[1][1]) / w * float(frame.extent.y) * 0.5;
}

VertexOut streak_vertex(uint id, float2 corner) {
    const bool snow = frame.precipitation_kind == 1u;
    const float3 seed = hash3(id, 1u);
    const float3 box = float3(2.0 * frame.precipitation_radius,
                              frame.precipitation_height,
                              2.0 * frame.precipitation_radius);
    const float speed_scale = 0.85 + 0.3 * seed.z;
    const float3 velocity =
        float3(frame.weather_wind.x * frame.precipitation_wind_drift,
               -frame.precipitation_fall_speed * speed_scale,
               frame.weather_wind.z * frame.precipitation_wind_drift);
    float3 path = seed * box +
                  float3(frame.weather_drift_x, -frame.weather_fall * speed_scale,
                         frame.weather_drift_z);
    if (snow) {
        const float phase = seed.x * two_pi;
        path.x += snow_wobble * sin(frame.weather_time * 1.7 + phase);
        path.z += snow_wobble * cos(frame.weather_time * 1.3 + phase * 1.7);
    }
    const float3 world = path + box * round((frame.camera_position - path) / box);
    const float3 offset = world - frame.camera_position;
    if (world.y < weather_cover_height(world.xz) + 0.02) {
        return culled();
    }
    const float3 view_direction = normalize(offset);
    const float fade = volume_fade(offset) * near_fade(length(offset));
    if (fade <= 0.0) {
        return culled();
    }

    const float3 tail = world - velocity * frame.precipitation_streak;
    const float4 head_clip = mul(frame.view_projection, float4(world, 1.0));
    const float4 tail_clip = mul(frame.view_projection, float4(tail, 1.0));
    if (head_clip.w < 0.1 || tail_clip.w < 0.1) {
        return culled();
    }
    const float2 head = head_clip.xy / head_clip.w;
    const float2 back = tail_clip.xy / tail_clip.w;
    const float2 half_extent = float2(frame.extent) * 0.5;
    const float2 span = (head - back) * half_extent;
    const float span_length = length(span);
    const float2 axis = span_length > 1e-3 ? span / span_length : float2(0.0, 1.0);
    const float2 side = float2(-axis.y, axis.x);
    const float width_pixels = frame.precipitation_size * pixels_per_world(head_clip.w);
    const float drawn_width = max(width_pixels, minimum_pixels);
    const float coverage = saturate(width_pixels / minimum_pixels);
    const float t = corner.y * 0.5 + 0.5;
    const float2 centre = lerp(back, head, t);
    const float2 pixel_offset = side * (corner.x * drawn_width * 0.5) +
                                axis * (corner.y * drawn_width * 0.5);
    VertexOut output;
    output.position =
        float4(centre + pixel_offset / half_extent,
               lerp(tail_clip.z / tail_clip.w, head_clip.z / head_clip.w, t), 1.0);
    output.uv = corner;
    output.shape = snow ? shape_flake : shape_streak;
    const float alpha = (snow ? flake_alpha : streak_alpha) * fade * coverage;
    output.shade =
        float4(precipitation_radiance(world, view_direction, snow ? 0.4 : 0.7, snow ? 0.25 : 0.06), alpha);
    return output;
}

VertexOut main(uint vertex_id : SV_VertexID) {
    return streak_vertex(vertex_id / 6u, corners[vertex_id % 6u]);
}
