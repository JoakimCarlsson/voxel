#include "particle_field.hlsli"

static const uint salt_period = 16u;
static const uint salt_phase = 17u;
static const uint salt_site = 18u;
static const uint salt_scale = 22u;
static const uint salt_angle = 23u;

FieldVertexOut main(uint vertex_id : SV_VertexID) {
    const ParticleField field = particle_fields[particle_push.count];
    const uint id = vertex_id >> 2u;
    const float2 corner = field_corners[vertex_id & 3u];

    const float period = (field.impact_lifetime / impact_duty) *
                         (0.75 + 0.5 * field_unit(field.seed, id, salt_period));
    const float cycles = max(round(field_clock_wrap / period), 1.0);
    const float duty = min(field.impact_lifetime * cycles / field_clock_wrap, 1.0);
    const float turns = (field.clock / field_clock_wrap) * cycles +
                        field_unit(field.seed, id, salt_phase);
    const float whole = floor(turns);
    const float within = turns - whole;
    if (within >= duty) {
        return field_culled();
    }
    const uint cycle = uint(fmod(whole, cycles));
    const uint site = id ^ (cycle * 0x632be5abu);
    const float3 unit = field_unit3(field.seed, site, salt_site);
    const float2 lattice = float2(unit.x * field.extents.x, unit.z * field.extents.z);
    const float2 xz = lattice + field.extents.xz * round((field.center.xz - lattice) / field.extents.xz);
    const float ground = cover_height(xz);
    if (ground <= no_cover_height) {
        return field_culled();
    }
    const float3 world = float3(xz.x, ground + impact_lift, xz.y);
    const float3 offset = world - field.center;
    const float3 to_camera = world - frame.camera_position;
    const float camera_distance = length(to_camera);
    const float fade = field_edge_fade(field, offset) * field_near_fade(field, camera_distance);
    if (fade <= 0.0) {
        return field_culled();
    }

    const float progress = within / duty;
    const float scaled = progress * float(impact_samples - 1u);
    const uint lower = min(uint(scaled), impact_samples - 2u);
    const float blend = scaled - float(lower);
    const float4 color = lerp(field.impact_color[lower], field.impact_color[lower + 1u], blend);
    const float scale_a = field.impact_scale[lower / 4u][lower % 4u];
    const float scale_b = field.impact_scale[(lower + 1u) / 4u][(lower + 1u) % 4u];
    const float size = field.impact_size *
                       lerp(field.impact_scale_minimum, field.impact_scale_maximum,
                            field_unit(field.seed, site, salt_scale)) *
                       lerp(scale_a, scale_b, blend);
    if (size <= 0.0) {
        return field_culled();
    }
    float3 right = frame.camera_right;
    float3 up = frame.camera_up;
    if (field.impact_billboard == billboard_horizontal) {
        const float angle = field_unit(field.seed, site, salt_angle) * field_two_pi;
        right = float3(cos(angle), 0.0, sin(angle));
        up = float3(-sin(angle), 0.0, cos(angle));
    }
    const float3 corner_world = world + (right * corner.x + up * corner.y) * (size * 0.5);

    float3 radiance = color.rgb;
    if ((field.impact_flags & field_flag_analytic) != 0u) {
        const float3 lit = particle_analytic_radiance(world, to_camera / camera_distance,
                                                      field.impact_ambient_share, field.impact_anisotropy,
                                                      field.impact_scatter_floor);
        radiance *= lit + field.impact_emission;
    }
    radiance *= field.impact_energy;

    FieldVertexOut output;
    output.position = mul(frame.view_projection, float4(corner_world, 1.0));
    output.uv = corner;
    output.shape = field.impact_sprite | (((field.impact_flags & field_flag_additive) != 0u) ? shape_additive_bit : 0u);
    output.shade = float4(radiance, color.a * fade * field_fog_transmittance(world));
    return output;
}
