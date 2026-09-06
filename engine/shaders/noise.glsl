#ifndef VOXEL_NOISE_GLSL
#define VOXEL_NOISE_GLSL

#include "frame.glsl"

const float noise_pi = 3.14159265358979;
const vec2 r2_step = vec2(0.7548776662, 0.5698402910);

float interleaved_gradient_noise(uvec2 pixel) {
    const vec2 p = vec2(pixel);
    return fract(52.9829189 * fract(0.06711056 * p.x + 0.00583715 * p.y));
}

vec2 rand2(uvec2 pixel, uint salt) {
    const uvec2 shift = uvec2(salt * 17u + 3u, salt * 29u + 11u);
    const vec2 base = vec2(interleaved_gradient_noise(pixel + shift),
                           interleaved_gradient_noise(pixel + shift.yx + uvec2(7u, 5u)));
    return fract(base + float(frame.frame_index & 1023u) * r2_step);
}

vec2 disc_sample(vec2 u) {
    const vec2 offset = 2.0 * u - 1.0;
    if (offset.x == 0.0 && offset.y == 0.0) {
        return vec2(0.0);
    }
    float radius;
    float phi;
    if (abs(offset.x) > abs(offset.y)) {
        radius = offset.x;
        phi = (noise_pi / 4.0) * (offset.y / offset.x);
    } else {
        radius = offset.y;
        phi = noise_pi / 2.0 - (noise_pi / 4.0) * (offset.x / offset.y);
    }
    return radius * vec2(cos(phi), sin(phi));
}

void tangent_frame(vec3 normal, out vec3 tangent, out vec3 bitangent) {
    const vec3 helper = abs(normal.x) > 0.9 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0);
    tangent = normalize(cross(helper, normal));
    bitangent = cross(normal, tangent);
}

vec3 cosine_hemisphere(vec2 u, vec3 normal) {
    const vec2 d = disc_sample(u);
    const float z = sqrt(max(0.0, 1.0 - dot(d, d)));
    vec3 tangent;
    vec3 bitangent;
    tangent_frame(normal, tangent, bitangent);
    return normalize(tangent * d.x + bitangent * d.y + normal * z);
}

#endif
