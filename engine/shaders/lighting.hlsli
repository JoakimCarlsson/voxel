#ifndef VOXEL_LIGHTING_HLSLI
#define VOXEL_LIGHTING_HLSLI

float windowed_inverse_square(float distance_squared, float inv_range_sq) {
    const float factor = distance_squared * inv_range_sq;
    const float window = max(1.0 - factor * factor, 0.0);
    return window * window / max(distance_squared, 1e-4);
}

float spot_cone(float cos_angle, float scale, float offset) {
    const float ramp = clamp(cos_angle * scale + offset, 0.0, 1.0);
    return ramp * ramp;
}

float luminance(float3 color) {
    return dot(color, float3(0.2126, 0.7152, 0.0722));
}

float d_ggx(float n_dot_h, float roughness) {
    const float a = roughness * roughness;
    const float a2 = a * a;
    const float d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / max(3.14159265 * d * d, 1e-6);
}

float widened_roughness(float roughness, float angular_radius) {
    return sqrt(saturate(roughness * roughness + 0.5 * angular_radius));
}

float g_smith(float n_dot_v, float n_dot_l, float roughness) {
    const float r = roughness + 1.0;
    const float k = r * r * 0.125;
    const float gv = n_dot_v / (n_dot_v * (1.0 - k) + k);
    const float gl = n_dot_l / (n_dot_l * (1.0 - k) + k);
    return gv * gl;
}

float specular_lobe(float3 normal, float3 view, float3 to_light,
                    float n_dot_v, float n_dot_l, float roughness,
                    float lobe_roughness) {
    const float3 half_vector = normalize(to_light + view);
    const float n_dot_h = max(dot(normal, half_vector), 0.0);
    return d_ggx(n_dot_h, lobe_roughness) *
           g_smith(n_dot_v, n_dot_l, roughness) / (4.0 * n_dot_v * n_dot_l);
}

#endif
