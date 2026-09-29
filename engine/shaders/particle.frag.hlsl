#include "particle.hlsli"

[[vk::binding(2, 1)]] StructuredBuffer<ParticleLighting> particle_lighting;
[[vk::binding(4, 1)]] VOXEL_READONLY [[vk::image_format("rgba32f")]]
RWTexture2D<float4> gbuffer_position;

struct PixelIn {
    float4 frag_coord : SV_Position;
    [[vk::location(0)]] float2 uv : TEXCOORD0;
    [[vk::location(1)]] float3 world : TEXCOORD1;
    [[vk::location(2)]] nointerpolation uint index : TEXCOORD2;
    [[vk::location(3)]] nointerpolation float3 right : TEXCOORD3;
    [[vk::location(4)]] nointerpolation float3 up : TEXCOORD4;
    [[vk::location(5)]] float2 extent : TEXCOORD5;
    [[vk::location(6)]] nointerpolation float3 radiance : TEXCOORD6;
};

static const float minimum_alpha = 1.0 / 512.0;
static const float volumetric_gain = 2.0;
static const float smoke_erosion = 0.3;
static const float smoke_contrast = 2.2;

float lattice(int3 cell, uint salt) {
    const uint hashed = particle_hash(uint(cell.x) * 73856093u ^
                                      uint(cell.y) * 19349663u ^
                                      uint(cell.z) * 83492791u ^
                                      particle_hash(salt));
    return float(hashed >> 8u) / 16777216.0;
}

float value_noise(float3 p, uint salt) {
    const float3 cell = floor(p);
    const float3 f = p - cell;
    const float3 u = f * f * (3.0 - 2.0 * f);
    const int3 base = int3(cell);
    const float x00 = lerp(lattice(base, salt), lattice(base + int3(1, 0, 0), salt), u.x);
    const float x10 = lerp(lattice(base + int3(0, 1, 0), salt), lattice(base + int3(1, 1, 0), salt), u.x);
    const float x01 = lerp(lattice(base + int3(0, 0, 1), salt), lattice(base + int3(1, 0, 1), salt), u.x);
    const float x11 = lerp(lattice(base + int3(0, 1, 1), salt), lattice(base + int3(1, 1, 1), salt), u.x);
    return lerp(lerp(x00, x10, u.y), lerp(x01, x11, u.y), u.z);
}

float smoke_noise(float2 uv, uint seed, float age) {
    const float3 offset = float3(particle_unit(seed, 11u), particle_unit(seed, 12u),
                                 particle_unit(seed, 13u)) * 64.0;
    float3 p = float3(uv * 1.6, age * 0.9) + offset;
    float sum = 0.0;
    float amplitude = 0.5;
    for (uint octave = 0u; octave < 4u; ++octave) {
        sum += value_noise(p, seed + octave) * amplitude;
        p = p * 2.03 + float3(1.7, 9.2, 3.1);
        amplitude *= 0.5;
    }
    return sum / 0.9375;
}

bool cube_hit(Particle particle, float3 world, out float3 normal, out float3 hit) {
    const float3x3 rotation = particle_rotation(particle.seed, particle.angle);
    float3 origin;
    float3 direction;
    if (frame.orthographic != 0u) {
        direction = frame.camera_forward;
        origin = world - direction * (particle.size * 4.0);
    } else {
        origin = frame.camera_position;
        direction = normalize(world - frame.camera_position);
    }
    const float3 o = mul(transpose(rotation), origin - particle.position);
    const float3 d = mul(transpose(rotation), direction);
    const float half_size = particle.size * 0.5;
    const float3 dir = d + float3(d == 0.0) * 1e-6;
    const float3 t0 = (-half_size - o) / dir;
    const float3 t1 = (half_size - o) / dir;
    const float3 near_t = min(t0, t1);
    const float3 far_t = max(t0, t1);
    const float t_enter = max(max(near_t.x, near_t.y), near_t.z);
    const float t_exit = min(min(far_t.x, far_t.y), far_t.z);
    normal = float3(0.0, 0.0, 1.0);
    hit = world;
    if (t_enter > t_exit || t_exit <= 0.0) {
        return false;
    }
    float3 local_normal;
    if (near_t.x >= near_t.y && near_t.x >= near_t.z) {
        local_normal = float3(-sign(dir.x), 0.0, 0.0);
    } else if (near_t.y >= near_t.z) {
        local_normal = float3(0.0, -sign(dir.y), 0.0);
    } else {
        local_normal = float3(0.0, 0.0, -sign(dir.z));
    }
    normal = mul(rotation, local_normal);
    hit = origin + direction * max(t_enter, 0.0);
    return true;
}

float4 main(PixelIn input) : SV_Target0 {
    const Particle particle = particles[input.index];
    const ParticleStyle style = particle_styles[particle.style];
    const float2 uv = input.uv;
    const float r2 = dot(uv, uv);
    const float3 view = particle_view_direction(input.world);
    float3 surface = input.world;
    float alpha = 1.0;
    float3 normal = normalize(input.right * uv.x + input.up * uv.y +
                              view * sqrt(max(1.0 - r2, 0.0)));

    if (style.sprite == sprite_cube) {
        float3 hit;
        if (!cube_hit(particle, input.world, normal, hit)) {
            discard;
        }
        surface = hit;
    } else if (style.sprite == sprite_disc) {
        const float r = sqrt(r2);
        const float edge = max(fwidth(r) * 1.5, 1e-4);
        alpha = saturate((1.0 - r) / edge);
    } else if (style.sprite == sprite_streak) {
        const float along = saturate((uv.y + 1.0) * 0.5);
        alpha = (1.0 - uv.x * uv.x) * along * along;
    } else if (style.sprite == sprite_ring) {
        const float r = sqrt(r2);
        const float band = saturate(1.0 - abs(r - 0.72) / 0.22);
        alpha = band * band * (3.0 - 2.0 * band) * saturate((1.0 - r) * 8.0);
    } else {
        if (r2 >= 1.0) {
            discard;
        }
        const float falloff = 1.0 - r2;
        alpha = falloff * falloff;
        if (style.sprite == sprite_smoke) {
            const float n = smoke_noise(uv, particle.seed, particle.age);
            alpha = saturate((falloff * (0.5 + n) - smoke_erosion) *
                             smoke_contrast);
            normal = normalize(normal + (input.right * (n - 0.5) + input.up * (0.5 - n)) * 0.6);
        }
    }
    alpha *= particle.alpha;

    const int2 px = int2(input.frag_coord.xy);
    const float4 scene = gbuffer_position[px];
    if (scene.w > 0.0 && style.soft_distance > 0.0) {
        alpha *= saturate((scene.w - particle_view_distance(surface)) / style.soft_distance);
    }
    if (alpha < minimum_alpha) {
        discard;
    }

    const float3 color = particle.color;
    float3 radiance;
    if (style.shading == shading_unlit) {
        radiance = color;
    } else if (style.shading == shading_analytic) {
        radiance = color * (input.radiance + style.emission);
    } else {
        const ParticleLighting lighting = particle_lighting[input.index];
        float3 irradiance = particle_sh_irradiance(lighting, normal);
        if (style.shading == shading_volumetric) {
            irradiance = (irradiance * 0.65 + particle_sh_irradiance(lighting, -normal) * 0.35) * volumetric_gain;
        }
        radiance = color * irradiance + color * style.emission;
    }
    radiance *= style.energy;
    return float4(radiance * alpha, style.blend == blend_additive ? 0.0 : alpha);
}
