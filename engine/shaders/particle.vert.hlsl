#include "particle.hlsli"
#include "particle_analytic.hlsli"

[[vk::binding(2, 1)]] StructuredBuffer<ParticleLighting> particle_lighting;

struct VertexOut {
    float4 position : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
    [[vk::location(1)]] float3 world : TEXCOORD1;
    [[vk::location(2)]] nointerpolation uint index : TEXCOORD2;
    [[vk::location(3)]] nointerpolation float3 right : TEXCOORD3;
    [[vk::location(4)]] nointerpolation float3 up : TEXCOORD4;
    [[vk::location(5)]] float2 extent : TEXCOORD5;
    [[vk::location(6)]] nointerpolation float3 radiance : TEXCOORD6;
};

static const float2 corners[6] = {float2(-1.0, -1.0), float2(1.0, -1.0),
                                  float2(1.0, 1.0),   float2(-1.0, -1.0),
                                  float2(1.0, 1.0),   float2(-1.0, 1.0)};

VertexOut main(uint vertex_index : SV_VertexID) {
    const uint index = vertex_index / 6u;
    const float2 corner = corners[vertex_index % 6u];
    const Particle particle = particles[index];
    const ParticleStyle style = particle_styles[particle.style];
    const float3 view = particle_view_direction(particle.position);
    const float c = cos(particle.angle);
    const float s = sin(particle.angle);

    float3 right = frame.camera_right * c + frame.camera_up * s;
    float3 up = frame.camera_up * c - frame.camera_right * s;
    float half_width = particle.size * 0.5;
    float half_height = half_width;
    if (style.billboard == billboard_velocity) {
        const float3 flat = particle.velocity - view * dot(particle.velocity, view);
        const float speed = length(flat);
        if (speed > 1e-4) {
            up = flat / speed;
            right = normalize(cross(up, view));
            half_height += 0.5 * length(particle.velocity) * style.velocity_stretch;
        }
    } else if (style.billboard == billboard_horizontal) {
        right = float3(c, 0.0, s);
        up = float3(-s, 0.0, c);
    }
    if (style.sprite == sprite_cube) {
        right = frame.camera_right;
        up = frame.camera_up;
        half_width = particle.size * cube_quad_scale;
        half_height = half_width;
    }

    VertexOut output;
    output.world = particle.position + right * (corner.x * half_width) +
                   up * (corner.y * half_height);
    output.position = mul(frame.view_projection, float4(output.world, 1.0));
    output.uv = corner;
    output.index = index;
    output.right = right;
    output.up = up;
    output.extent = float2(half_width, half_height);
    output.radiance = float3(0.0, 0.0, 0.0);
    if (style.shading == shading_analytic) {
        output.radiance = particle_analytic_radiance(
            particle.position, -view, style.ambient_share, style.anisotropy,
            style.scatter_floor);
    }
    return output;
}
