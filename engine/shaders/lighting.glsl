#ifndef VOXEL_LIGHTING_GLSL
#define VOXEL_LIGHTING_GLSL

float windowed_inverse_square(float distance_squared, float inv_range_sq) {
    const float factor = distance_squared * inv_range_sq;
    const float window = max(1.0 - factor * factor, 0.0);
    return window * window / max(distance_squared, 1e-4);
}

float spot_cone(float cos_angle, float scale, float offset) {
    const float ramp = clamp(cos_angle * scale + offset, 0.0, 1.0);
    return ramp * ramp;
}

float luminance(vec3 color) {
    return dot(color, vec3(0.2126, 0.7152, 0.0722));
}

#endif
