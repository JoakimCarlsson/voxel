#include "particle_field.hlsli"

static const uint salt_position = 1u;
static const uint salt_speed = 4u;
static const uint salt_size = 5u;
static const uint salt_sway = 6u;
static const uint salt_twinkle = 7u;
static const uint salt_color = 8u;

float3 palette_sample(ParticleField field, float unit, out float alpha) {
    const float scaled = unit * float(field_ramp_samples - 1u);
    const uint lower = min(uint(scaled), field_ramp_samples - 2u);
    const float4 a = field.palette[lower];
    const float4 b = field.palette[lower + 1u];
    const float4 mixed = lerp(a, b, scaled - float(lower));
    alpha = mixed.a;
    return mixed.rgb;
}

FieldVertexOut main(uint vertex_id : SV_VertexID) {
    const ParticleField field = particle_fields[particle_push.count];
    const uint id = vertex_id >> 2u;
    const float2 corner = field_corners[vertex_id & 3u];

    const float3 unit = field_unit3(field.seed, id, salt_position);
    const float speed = round((1.0 + field.speed_random * (2.0 * field_unit(field.seed, id, salt_speed) - 1.0)) *
                              field_speed_steps) / field_speed_steps;
    const float3 phases = field_unit3(field.seed, id, salt_sway) * field_two_pi;
    const float3 sway = float3(field.sway.x * sin(field.phase.x + phases.x),
                               field.sway.y * sin(2.0 * field.phase.x + phases.y),
                               field.sway.z * cos(field.phase.y + phases.z));
    const float3 path = unit * field.extents + field.travel * speed + field.drift + sway;
    const float3 world = field_wrap(path, field.center, field.extents);
    const float3 velocity = field.velocity * speed + field.wind;
    if ((field.flags & field_flag_cover_stop) != 0u && cover_blocks_path(world, velocity)) {
        return field_culled();
    }

    const float3 offset = world - field.center;
    const float3 to_camera = world - frame.camera_position;
    const float camera_distance = length(to_camera);
    float fade = field_edge_fade(field, offset) * field_near_fade(field, camera_distance);
    fade *= lerp(1.0, 0.5 + 0.5 * sin(field.phase.z + field_unit(field.seed, id, salt_twinkle) * field_two_pi),
                 field.twinkle);
    if (fade <= 0.0) {
        return field_culled();
    }

    const float3 tail = world - velocity * field.stretch;
    const float4 head_clip = mul(frame.view_projection, float4(world, 1.0));
    const float4 tail_clip = mul(frame.view_projection, float4(tail, 1.0));
    if (head_clip.w < 0.1 || tail_clip.w < 0.1) {
        return field_culled();
    }
    const float2 head = head_clip.xy / head_clip.w;
    const float2 back = tail_clip.xy / tail_clip.w;
    const float2 half_extent = float2(frame.extent) * 0.5;
    const float2 span = (head - back) * half_extent;
    const float span_length = length(span);
    const float2 axis = span_length > 1e-3 ? span / span_length : float2(0.0, 1.0);
    const float2 side = float2(-axis.y, axis.x);
    const float size = field.size * (1.0 + field.size_random * (2.0 * field_unit(field.seed, id, salt_size) - 1.0));
    const float width_pixels = size * field_pixels_per_world(head_clip.w);
    const float drawn_width = max(width_pixels, field.minimum_pixels);
    const float coverage = field.minimum_pixels > 0.0 ? saturate(width_pixels / field.minimum_pixels) : 1.0;
    const float t = corner.y * 0.5 + 0.5;
    const float2 centre = lerp(back, head, t);
    const float2 pixel_offset = side * (corner.x * drawn_width * 0.5) +
                                axis * (corner.y * drawn_width * 0.5);

    float alpha_ramp;
    float3 tint = palette_sample(field, field_unit(field.seed, id, salt_color), alpha_ramp);
    float3 radiance = field.color * tint;
    if ((field.flags & field_flag_analytic) != 0u) {
        const float3 lit = particle_analytic_radiance(world, to_camera / camera_distance, field.ambient_share,
                                                      field.anisotropy, field.scatter_floor);
        radiance *= lit + field.emission;
    }
    radiance *= field.energy;

    FieldVertexOut output;
    output.position =
        float4(centre + pixel_offset / half_extent,
               lerp(tail_clip.z / tail_clip.w, head_clip.z / head_clip.w, t), 1.0);
    output.uv = corner;
    output.shape = field.sprite | (((field.flags & field_flag_additive) != 0u) ? shape_additive_bit : 0u);
    output.shade = float4(radiance, field.alpha * alpha_ramp * fade * coverage * field_fog_transmittance(world));
    return output;
}
